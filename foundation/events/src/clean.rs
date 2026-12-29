//! Taking secrets out of a log that was already written.
//!
//! Older versions wrote keys of services into the log. An edit in place breaks the chain, so the log
//! is written again beside the old one, chained anew from the first change on, checked to its end,
//! and only then takes the old one's place. Where the old chain was broken, the new one is broken at
//! the same record: damage is not hidden.
//!
//! The folders beside `events`, in the order they appear; a crash at any moment leaves one whole log:
//! `events-cleaning` (being written), `events-clean` (whole and checked), `events-with-keys` (the
//! old one, about to be deleted).

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ep_types::Hash;
use serde_json::json;

use crate::{EventError, Record, Result, record_hash, segment_path, segments};

/// Says that a log was looked through and holds no secret (older programs do not know this file).
const DONE: &str = "keys-removed";

const CLEANING: &str = "-cleaning";
const CLEAN: &str = "-clean";
const KEYED: &str = "-with-keys";

/// What a pass over a log saw.
#[derive(Default)]
struct Walk {
    /// Lines a secret was taken out of.
    removed: u64,
    /// Of all lines without their secrets, and of whether each fits its chain.
    digest: blake3::Hasher,
}

/// Takes secrets out of single lines and chains the records anew.
struct Chain<'a> {
    secrets: &'a [(&'a str, &'a str)],
    seq: u64,
    old: Hash,
    new: Hash,
}

impl Chain<'_> {
    /// One line as it is to be kept, and whether a secret was in it.
    fn line(&mut self, raw: &[u8], digest: &mut blake3::Hasher) -> Result<(Vec<u8>, bool)> {
        let record = raw
            .strip_suffix(b"\n")
            .and_then(|l| serde_json::from_slice::<Record>(l).ok());
        let Some(mut r) = record else {
            // Torn or damaged: it stays as it is, but for a secret.
            let (text, removed) = without_strings(raw, self.secrets);
            digest.update(b"damaged");
            digest.update(&text);
            return Ok((text, removed));
        };
        let links = r.prev == self.old && r.seq == self.seq + 1;
        let whole = record_hash(&r.prev, r.seq, &r.event)? == r.hash;
        let mut removed = false;
        for (command, field) in self.secrets {
            if r.event.data.get("command").and_then(|c| c.as_str()) == Some(command)
                && let Some(v) = r
                    .event
                    .data
                    .get_mut("input")
                    .and_then(|i| i.get_mut(*field))
                && !v.is_null()
                && *v != json!({ "secret": true })
            {
                *v = json!({ "secret": true });
                removed = true;
            }
        }
        digest.update(&[u8::from(links), u8::from(whole)]);
        digest.update(&r.seq.to_le_bytes());
        digest.update(&serde_json::to_vec(&r.event)?);
        let same = !removed && self.old == self.new;
        (self.seq, self.old) = (r.seq, r.hash);
        if same {
            self.new = r.hash;
            return Ok((raw.to_vec(), false));
        }
        if links {
            r.prev = self.new;
        }
        if whole {
            r.hash = record_hash(&r.prev, r.seq, &r.event)?;
        }
        self.new = r.hash;
        let mut line = serde_json::to_vec(&r)?;
        line.push(b'\n');
        Ok((line, removed))
    }
}

/// A line that is no record, with the text of every secret field replaced.
fn without_strings(raw: &[u8], secrets: &[(&str, &str)]) -> (Vec<u8>, bool) {
    let mut now = raw.to_vec();
    let mut removed = false;
    let fields: BTreeSet<&str> = secrets.iter().map(|(_, f)| *f).collect();
    for field in fields {
        let name = format!("\"{field}\":\"").into_bytes();
        let mut from = 0;
        while let Some(i) = now
            .get(from..)
            .and_then(|rest| rest.windows(name.len()).position(|w| w == name))
        {
            let start = from + i + name.len() - 1;
            let mut end = start + 1;
            while end < now.len() && now[end] != b'"' && now[end] != b'\n' {
                end += if now[end] == b'\\' { 2 } else { 1 };
            }
            let end = match now.get(end) {
                Some(b'"') => end + 1,
                Some(_) => end,
                None => now.len(),
            };
            now.splice(start..end, *b"{\"secret\":true}");
            removed = true;
            from = start;
        }
    }
    (now, removed)
}

/// Go through a log and give every line, as it is to be kept, to `keep` with its segment. Each
/// segment begins with nothing, so that an empty one is seen too.
fn walk(
    dir: &Path,
    secrets: &[(&str, &str)],
    mut keep: impl FnMut(u32, &[u8]) -> io::Result<()>,
) -> Result<Walk> {
    let mut seen = Walk::default();
    let zero = Hash::from_bytes([0; 32]);
    let mut chain = Chain {
        secrets,
        seq: 0,
        old: zero,
        new: zero,
    };
    for segment in segments(dir)? {
        seen.digest.update(&segment.to_le_bytes());
        keep(segment, &[])?;
        let mut reader = BufReader::new(File::open(segment_path(dir, segment))?);
        let mut raw = Vec::new();
        loop {
            raw.clear();
            if reader.read_until(b'\n', &mut raw)? == 0 {
                break;
            }
            let (line, removed) = chain.line(&raw, &mut seen.digest)?;
            seen.removed += u64::from(removed);
            keep(segment, &line)?;
        }
    }
    Ok(seen)
}

fn beside(dir: &Path, suffix: &str) -> PathBuf {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    dir.with_file_name(format!("{name}{suffix}"))
}

/// Rename a folder; one just written may be held for a moment by a virus scanner.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// Make names in a folder last. Where a folder cannot be opened as a file, the system does it itself.
fn sync_folder(dir: &Path) -> io::Result<()> {
    File::open(dir).map_or(Ok(()), |f| f.sync_all())
}

pub(crate) fn mark(dir: &Path) -> io::Result<()> {
    let f = File::create(dir.join(DONE))?;
    f.sync_all()?;
    sync_folder(dir)
}

fn remove(dir: &Path) -> io::Result<()> {
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Finish or undo what a crash left half-way.
fn recover(dir: &Path, now_ms: i64) -> io::Result<()> {
    let (clean, keyed) = (beside(dir, CLEAN), beside(dir, KEYED));
    remove(&beside(dir, CLEANING))?;
    match (clean.exists(), keyed.exists(), dir.exists()) {
        // The old log is still in its place and may have grown since: begin again.
        (true, false, true) => remove(&clean)?,
        (true, _, false) => rename(&clean, dir)?,
        // An older program began a new log meanwhile: that one goes on, the whole one stays beside it.
        (true, true, true) => rename(&clean, &beside(dir, &format!("-broken-{now_ms}")))?,
        (false, true, false) => rename(&keyed, dir)?,
        _ => {}
    }
    if dir.exists() {
        remove(&keyed)?;
    }
    Ok(())
}

/// Where a test lets the work end, as a crash would.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Until {
    #[cfg(test)]
    Writing,
    #[cfg(test)]
    Checked,
    #[cfg(test)]
    OldMoved,
    #[cfg(test)]
    NewInPlace,
    End,
}

fn clean_one(dir: &Path, secrets: &[(&str, &str)], now_ms: i64, until: Until) -> Result<u64> {
    recover(dir, now_ms)?;
    if !dir.exists() || dir.join(DONE).exists() {
        return Ok(0);
    }
    let old = walk(dir, secrets, |_, _| Ok(()))?;
    if old.removed == 0 {
        mark(dir)?;
        return Ok(0);
    }
    let (cleaning, clean, keyed) = (
        beside(dir, CLEANING),
        beside(dir, CLEAN),
        beside(dir, KEYED),
    );
    fs::create_dir(&cleaning)?;
    let mut out: Option<(u32, BufWriter<File>)> = None;
    let finish = |w: BufWriter<File>| -> io::Result<()> {
        w.into_inner()
            .map_err(io::IntoInnerError::into_error)?
            .sync_all()
    };
    walk(dir, secrets, |segment, line| {
        if out.as_ref().is_none_or(|(s, _)| *s != segment) {
            if let Some((_, w)) = out.take() {
                finish(w)?;
            }
            let file = File::create(segment_path(&cleaning, segment))?;
            out = Some((segment, BufWriter::new(file)));
        }
        out.as_mut().map_or(Ok(()), |(_, w)| w.write_all(line))
    })?;
    if let Some((_, w)) = out.take() {
        finish(w)?;
    }
    #[cfg(test)]
    if until == Until::Writing {
        return Ok(0);
    }
    // The same records, the same faults, and no secret: only then may it take the old one's place.
    let new = walk(&cleaning, secrets, |_, _| Ok(()))?;
    if new.removed != 0 || new.digest.finalize() != old.digest.finalize() {
        remove(&cleaning)?;
        return Err(EventError::NotCleaned);
    }
    mark(&cleaning)?;
    let parent = dir.parent().unwrap_or(dir);
    rename(&cleaning, &clean)?;
    sync_folder(parent)?;
    #[cfg(test)]
    if until == Until::Checked {
        return Ok(0);
    }
    if let Err(e) = rename(dir, &keyed) {
        remove(&clean)?;
        return Err(e.into());
    }
    #[cfg(test)]
    if until == Until::OldMoved {
        return Ok(0);
    }
    if let Err(e) = rename(&clean, dir) {
        rename(&keyed, dir)?;
        return Err(e.into());
    }
    sync_folder(parent)?;
    if until == Until::End {
        remove(&keyed)?;
    }
    Ok(old.removed)
}

/// The logs in the folder of `dir`: itself, and those kept aside because they were damaged.
fn logs(dir: &Path) -> io::Result<BTreeSet<PathBuf>> {
    let mut all = BTreeSet::from([dir.to_path_buf()]);
    let aside = format!(
        "{}-broken-",
        dir.file_name().unwrap_or_default().to_string_lossy()
    );
    let parent = dir.parent().unwrap_or(dir);
    if !parent.exists() {
        return Ok(all);
    }
    for entry in fs::read_dir(parent)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let name = [CLEANING, CLEAN, KEYED]
            .iter()
            .find_map(|s| name.strip_suffix(s))
            .unwrap_or(&name);
        if let Some(when) = name.strip_prefix(&aside)
            && when.bytes().all(|b| b.is_ascii_digit())
        {
            all.insert(dir.with_file_name(name));
        }
    }
    Ok(all)
}

/// Whether the log in `dir`, or one kept aside beside it, was not yet looked through.
///
/// # Errors
/// Disk error.
pub fn may_hold_secrets(dir: &Path) -> Result<bool> {
    Ok(logs(dir)?.iter().any(|d| {
        beside(d, KEYED).exists()
            || (!d.join(DONE).exists() && segments(d).is_ok_and(|s| !s.is_empty()))
    }))
}

/// Take secrets out of the log in `dir` and of the damaged ones kept aside beside it. Each is done
/// once; later calls cost nothing. `secrets` names commands and the field of their input that is one.
/// Returns how many were taken out. No program may have the log open meanwhile.
///
/// # Errors
/// Disk error, or the new log did not come out as the old one. The old one is then still there.
pub fn clean(dir: &Path, secrets: &[(&str, &str)], now_ms: i64) -> Result<u64> {
    let mut removed = 0;
    let mut failed = None;
    for log in logs(dir)? {
        match clean_one(&log, secrets, now_ms, Until::End) {
            Ok(n) => removed += n,
            Err(e) => failed = Some(e),
        }
    }
    failed.map_or(Ok(removed), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, EventLog};
    use ep_types::Actor;

    const KEY: &str = "sk-made-up-0123456789";
    const SECRETS: &[(&str, &str)] = &[("t.add", "key")];

    fn ev(i: i64, key: Option<&str>) -> Event {
        Event {
            at_ms: i,
            actor: Actor::User,
            kind: "command.completed".into(),
            data: json!({ "command": "t.add", "input": { "key": key, "n": i, "x": 0.1 } }),
        }
    }

    fn by_an_older_version(dir: &Path) {
        fs::remove_file(dir.join(DONE)).unwrap();
    }

    /// A log of 30 records in three segments, with a key at the given records.
    fn log_with(dir: &Path, keys: &[i64]) {
        let log = EventLog::open(dir).unwrap();
        for i in 1..=30 {
            log.append(ev(i, keys.contains(&i).then_some(KEY))).unwrap();
        }
        drop(log);
        by_an_older_version(dir);
        let text = fs::read_to_string(segment_path(dir, 1)).unwrap();
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        for (n, part) in (1..).zip(lines.chunks(10)) {
            fs::write(segment_path(dir, n), part.concat()).unwrap();
        }
    }

    fn holds_key(root: &Path) -> bool {
        fs::read_dir(root).unwrap().any(|e| {
            let p = e.unwrap().path();
            if p.is_dir() {
                holds_key(&p)
            } else {
                String::from_utf8_lossy(&fs::read(&p).unwrap()).contains("made-up")
            }
        })
    }

    fn folders(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    /// Whole, all 30 records in their places, and it goes on.
    fn is_whole(dir: &Path) {
        let log = EventLog::open(dir).unwrap();
        let mut seen = vec![];
        log.replay(1, |r| seen.push((r.seq, r.event.at_ms)))
            .unwrap();
        assert_eq!(
            seen,
            (1..=30_i64)
                .map(|i| (i.cast_unsigned(), i))
                .collect::<Vec<_>>()
        );
        assert_eq!(segments(dir).unwrap(), [1, 2, 3]);
    }

    #[test]
    fn a_key_goes_from_any_segment_and_the_chain_holds() {
        for keys in [&[1][..], &[15], &[30], &[1, 10, 11, 15, 30]] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("events");
            log_with(&dir, keys);
            assert!(holds_key(root.path()) && may_hold_secrets(&dir).unwrap());
            assert_eq!(clean(&dir, SECRETS, 5).unwrap(), keys.len() as u64);
            assert!(!holds_key(root.path()) && !may_hold_secrets(&dir).unwrap());
            assert_eq!(folders(root.path()), ["events"]);
            is_whole(&dir);
            let log = EventLog::open(&dir).unwrap();
            let mut taken = vec![];
            log.replay(1, |r| {
                if r.event.data["input"]["key"] == json!({ "secret": true }) {
                    taken.push(r.event.at_ms);
                }
            })
            .unwrap();
            assert_eq!(taken, keys);
            assert_eq!(log.append(ev(31, None)).unwrap(), 31);
            assert_eq!(clean(&dir, SECRETS, 6).unwrap(), 0, "done once");
        }
    }

    #[test]
    fn a_log_without_a_key_is_not_written() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("events");
        log_with(&dir, &[]);
        let read = || [1, 2, 3].map(|n| fs::read(segment_path(&dir, n)).unwrap());
        let changed = || {
            [1, 2, 3].map(|n| {
                fs::metadata(segment_path(&dir, n))
                    .unwrap()
                    .modified()
                    .unwrap()
            })
        };
        let before = (read(), changed());
        assert_eq!(clean(&dir, SECRETS, 5).unwrap(), 0);
        assert_eq!((read(), changed()), before);
        assert_eq!(folders(root.path()), ["events"]);
        // A library that has no log yet.
        assert_eq!(
            clean(&root.path().join("new/events"), SECRETS, 5).unwrap(),
            0
        );
    }

    #[test]
    fn a_crash_at_any_moment_leaves_one_whole_log() {
        for until in [
            Until::Writing,
            Until::Checked,
            Until::OldMoved,
            Until::NewInPlace,
        ] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("events");
            log_with(&dir, &[3, 25]);
            clean_one(&dir, SECRETS, 5, until).unwrap();
            assert!(
                may_hold_secrets(&dir).unwrap() || !dir.exists(),
                "{until:?}"
            );
            clean(&dir, SECRETS, 6).unwrap();
            assert!(!holds_key(root.path()), "{until:?}");
            assert_eq!(folders(root.path()), ["events"], "{until:?}");
            is_whole(&dir);
        }
    }

    #[test]
    fn a_log_begun_by_an_older_program_after_a_crash_goes_on() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("events");
        log_with(&dir, &[3]);
        clean_one(&dir, SECRETS, 5, Until::OldMoved).unwrap();
        EventLog::open(&dir)
            .unwrap()
            .append(ev(1, Some(KEY)))
            .unwrap();
        by_an_older_version(&dir);
        clean(&dir, SECRETS, 6).unwrap();
        assert!(!holds_key(root.path()));
        assert_eq!(folders(root.path()), ["events", "events-broken-6"]);
        assert_eq!(EventLog::open(&dir).unwrap().last_seq(), 1);
        is_whole(&root.path().join("events-broken-6"));
    }

    #[test]
    fn damage_stays_to_be_seen_and_its_key_goes() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("events");
        log_with(&dir, &[2, 12, 24, 30]);
        // One record changed by hand, one line no longer readable with its key in it, a torn end.
        let two = segment_path(&dir, 2);
        let text = fs::read_to_string(&two).unwrap();
        let text = text
            .replacen("\"n\":15", "\"n\":99", 1)
            .replacen("{\"seq\":12", "{seq:12", 1);
        fs::write(&two, text).unwrap();
        let three = segment_path(&dir, 3);
        let text = fs::read_to_string(&three).unwrap();
        fs::write(&three, &text[..text.rfind("made-up").unwrap() + 9]).unwrap();
        let broken = |dir: &Path| {
            let (mut bad, mut last) = (vec![], Hash::from_bytes([0; 32]));
            for s in segments(dir).unwrap() {
                for l in fs::read_to_string(segment_path(dir, s)).unwrap().lines() {
                    let Ok(r) = serde_json::from_str::<Record>(l) else {
                        continue;
                    };
                    if r.prev != last || record_hash(&r.prev, r.seq, &r.event).unwrap() != r.hash {
                        bad.push(r.seq);
                    }
                    last = r.hash;
                }
            }
            bad
        };
        assert_eq!(broken(&dir), [13, 15]);
        // A crash just after a new segment was made leaves it empty.
        fs::write(segment_path(&dir, 4), "").unwrap();
        // The same log once in use and once kept aside.
        let aside = root.path().join("events-broken-77");
        fs::create_dir(&aside).unwrap();
        for n in 1..=4 {
            fs::copy(segment_path(&dir, n), segment_path(&aside, n)).unwrap();
        }
        assert_eq!(clean(&dir, SECRETS, 5).unwrap(), 8);
        assert!(!holds_key(root.path()));
        assert_eq!(folders(root.path()), ["events", "events-broken-77"]);
        assert_eq!(broken(&dir), [13, 15]);
        assert_eq!(broken(&aside), [13, 15]);
        assert_eq!(segments(&dir).unwrap(), [1, 2, 3, 4]);
        fs::remove_file(segment_path(&dir, 4)).unwrap();
        assert_eq!(
            EventLog::open(&dir).unwrap().last_seq(),
            29,
            "only the torn end is cut"
        );
    }

    #[test]
    fn a_log_that_cannot_be_written_again_stays_and_is_done_later() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("events");
        log_with(&dir, &[3]);
        // A file stands where the new log would be written.
        let in_the_way = beside(&dir, CLEANING);
        fs::write(&in_the_way, "").unwrap();
        assert!(clean(&dir, SECRETS, 5).is_err());
        assert!(may_hold_secrets(&dir).unwrap());
        is_whole(&dir);
        fs::remove_file(&in_the_way).unwrap();
        assert_eq!(clean(&dir, SECRETS, 6).unwrap(), 1);
        assert!(!holds_key(root.path()));
        is_whole(&dir);
    }
}
