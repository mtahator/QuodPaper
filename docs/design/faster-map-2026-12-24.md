# A faster library map, and Discover made ahead: problems and solutions

Date: 2026-12-24 · Status: **proposed, nothing built yet** · Engines: Connections, Knowledge,
Inference; the Reader · Design it adds to: `docs/design/connections-2026-12-16.md` (§17 map,
§18 Discover, §21 made ahead) · In short: `docs/design/faster-map-problems-2026-12-24.md`
· The rest of the app (problems 8–37): `docs/design/app-audit-2026-12-25.md` · Phases and test cases for
all 37: `docs/design/app-fix-plan-2026-12-25.md`

The library map takes 2 to 4.5 seconds to open, every time, also when no paper has changed. This
document says where the time goes, what to change, and how Discover can be ready before it is
opened.

| # | Problem | Solution | State |
|---|---|---|---|
| 1 | The search for method names and the comparing of links repeat the same work | One pass over the words; each paper's telling paragraphs chosen once | built, same links (§3) |
| 2 | The finished map is thrown away and made again at every opening | Keep it until something it is made of changes | built (§4) |
| 3 | Texts are embedded one at a time | Eight at a time in the same server | built, same vectors (§5) |
| 4 | The map embeds paragraphs the search index has already embedded | Take the vectors that are there | built (§6) |
| 5 | Papers taken out of the library stay on the map, named by an id | Only papers of the library on the map | built; its end-to-end checks are still to run |
| 6 | An empty window while the map is made | Say at once that it is being made | built (§2); its end-to-end checks are still to run |
| 7 | Discover starts its work only when a person asks for it | Make it ahead in the background and keep it | built; its end-to-end checks are still to run |

## 1. What was measured

The released 0.2.1 app on Windows, on a copy of a real library: 20 papers, 26 kept profiles, 77
links. Times come from the window's own network events.

- `connections.map` took 4478, 3846 and 3841 ms on three openings in a row. Drawing took about 80 ms.
- The app's log of the same computer has 16 openings between 2.1 and 4.5 seconds.

Where the time goes, for 26 profiles:

| Stage | Time |
|---|---|
| Learning the methods again (`relearn`) | 2191 ms, of which finding names in the text 2101 ms |
| Comparing papers for links (`fuse::edges`) | 1822 ms |
| Learning the names (`learn_from`) | 231 ms |
| Reading the profiles from the database | 37 ms |
| Placing papers, topics and shared marks | 28 ms |

It gets worse as the library grows. With made-up libraries of the same kind of profiles:

| Papers | `relearn` | `fuse::edges` |
|---|---|---|
| 60 | 5.4 s | 9.0 s |
| 150 | 13.2 s | 56.9 s |

Reading a paper for the map, the first time, is a separate cost: with a server answering the
questions, preparation took 31.2 s and embedding was going on for 31.1 s of it.

## 2. Problems 5 and 6: the two small ones

**5. Papers that are no longer in the library.** The map without a list of papers takes every kept
profile (`library_map` in `engines/connections/facade/src/link.rs`). The profile of a removed paper
stays, so 26 papers were drawn for a library of 20, and six had the start of an id for a title.

- Without a list, take only the profiles of papers in the library (`library_papers`). The same rule
  should hold for `connections.graph` and `connections.related`; check both.
- Do not delete the profile: a paper that is restored is then on the map again at once.
- Test: a profile of a paper that `workspace.list_papers` does not name is not on the map.

**6. Nothing is said while the map is made.** `ui/reader/src/connections/MapView.tsx` shows an empty
canvas until the answer comes. Show a line in its place while there is no map yet, with its text in
`ui/kit/src/i18n.ts` beside `map.reading`. When a newer map is loading, the old one stays on the
screen.

## 3. Problem 1: the same work, repeated

**Names.** `known_mentions` (`engines/connections/core/src/profile.rs`) looks, at each word of a
paper, for the longest known name that starts there. It tries every length from the longest down and
builds a cleaned key for each, although most words start no name at all.

- Remember every beginning of the known names. Add one word at a time and stop as soon as no known
  name begins that way; the longest one met is the answer.

**Links.** `meaning` (`engines/connections/core/src/fuse.rs`) chooses the telling paragraphs of the
second paper again for each telling paragraph of the first. Choose them once per pair.

A trial of both changes, outside the product:

| | Before | Trial |
|---|---|---|
| `relearn`, 26 papers | 2191 ms | 274 ms |
| `fuse::edges`, 26 papers | 1822 ms | 290 ms |
| `relearn`, 60 papers | 5.4 s | 0.6 s |
| `fuse::edges`, 60 papers | 9.0 s | 1.6 s |

The names, equations and links found were identical at both sizes. The repository's tests have not
been run on the trial. An opening of about one second is an estimate, not a measurement.

**One trap.** A key is made from the whole piece of text, not from its words one by one. "A\*" becomes
"astar", and an accent that a PDF set apart ("Schr¨odinger") joins two pieces into one word. The
trial adds words one by one and can miss such names. Where a `*` or a loose accent stands between
two words, the words must be read again from the whole piece.

- Test: the new search and the old one give the same answer from every word of texts with `A*`,
  loose accents, hyphens, soft hyphens, plurals, articles, lost ligatures and names inside names.

**Built (2026-12-25).** The engine alone with made-up papers of 60 paragraphs and a pack of 3000 methods
(`a_large_library_in_numbers`, by hand). The first two columns are a debug build before and after; links and map are
the same, byte for byte, with 20 and 40 papers. The last two are the new code in an optimised build:

| Papers | Links, before → after (debug) | Map, before → after (debug) | Links (optimised) | Map (optimised) |
|---|---|---|---|---|
| 20 | 32.1 → 4.8 s | 6.6 → 3.2 s | 0.86 s | 0.71 s |
| 40 | 134.0 → 13.2 s | 13.2 → 6.6 s | 2.0 s | 1.4 s |
| 150 | not run | not run | 12.7–12.8 s | 5.6–6.1 s, 228 MB at most |

Opening the kept map again took about 0.01 s with 20 papers and 0.32 s with 150 (0.56 s when the test also read the
answer back into its types). The time goes with the size of the answer: these made-up papers have 7820 links with their
quotes, 15 MB, far more than a real library had for its size (77 links for 20 papers).

## 4. Problem 2: the finished map is thrown away

Each opening reads the profiles, learns the methods and compares all papers again. Nothing of it
changes until a paper does.

- Keep the finished map in the Connections engine, by the papers it was asked for.
- Keep it in the library's database as well, so that the first opening after a start is quick too.
- A kept map must never be stale. Make it again when:
  - a profile is written, or a paper is added, removed or restored;
  - the links are made again, or an explanation is added to one of them;
  - a knowledge pack is installed or removed;
  - another library is opened;
  - the versions the profiles or links are made with change (`PROFILE_VERSION`, `FUSE_VERSION`).
- A map that was being made while one of these happened is not kept.
- Tests: a second opening makes nothing again; each change above makes a new one.

The expected result is an opening that is close to instant. This is not measured yet. Problem 1 is
still worth solving: it is what a person waits for after each change.

## 5. Problem 3: texts are embedded one at a time

The embedding server is started with one slot (`-np 1` in
`engines/inference/adapters/llamacpp/src/lib.rs`), so the texts of a request wait for each other.
With the e5-small-v2 model, for 64 texts:

| Setting | Time |
|---|---|
| Now: processor, one at a time | 1.9–2.5 s |
| Processor, eight at a time | 0.45–0.60 s |
| Graphics card, one at a time | 0.47 s |
| Graphics card, eight at a time | 0.28 s |

- Use eight slots **on the processor**. The graphics card stays free for the language model.
- The server divides its context among its slots, so context and batch sizes must be eight times
  512. The longest text stays 512 tokens; the place where long texts are cut must go on using 512.
- The vectors agree with today's (cosine 0.99999 or more), so kept vectors stay valid.
- This also makes search indexing and Discover faster.
- A computer with few processor cores gets fewer slots: half its threads, at least one, at most eight.

**Built (2026-12-25).** Checked by hand with e5-small-v2 (q8_0) on 16 threads, while other work ran on the computer. The
vectors agree (cosine at least 0.9999), and the server took 245 MB at most. 64 made-up texts in one request:

| Texts | One slot | Eight slots |
|---|---|---|
| 9 056 tokens in all | 4.7–6.7 s | 0.48–0.72 s |
| 14 997 tokens in all | 2.8–7.0 s | 0.78–1.7 s |

So the goal of 0.7 s for 64 texts holds, just, for texts as long as a paragraph, and not for longer ones: the by-hand
test, with still longer texts, took 2.0 s.

## 6. Problem 4: the same text is embedded twice

Knowledge embeds each passage of a paper for search. Connections then embeds the paper's paragraphs
for the map. In the measured library 1490 of 1572 paragraphs (95 %) were word for word a passage of
the search index.

- Knowledge offers the passage vectors of a paper with the name of the model that made them. This is
  an addition to its contract, made there first.
- Connections takes a vector only when the embedding model is the same and the text is exactly the
  same. It embeds the rest itself.
- Two cases that look the same and are not: Knowledge may embed a passage with a lead in front of it,
  and Connections shortens long paragraphs. In both, the text that was embedded differs, so the
  vector is not taken.
- Tests: with all vectors there, nothing is embedded; with another model, everything is.

## 7. Problem 7: Discover starts only when it is asked

**Today.** The walk is made when a person presses the button. It reads the bibliography (up to 60
entries, mostly one request each), asks the scholarly sources, and embeds what comes back. A finished
walk is already kept and shown at the next opening. "What links them" is worked out anew each time.

**Wanted.** Everything Discover shows is ready before it is opened, and is kept with the paper.

### 7.1 What is made, and in what order

For each paper that has a profile and no kept walk:

1. **Match the bibliography** with `knowledge.match_references`, which asks about the whole list in one
   or two requests. Single requests are left for the entries it did not match.
2. **Walk** with the settings Discover opens with: one level, 10 works from each.
3. **Embed, choose, group and place** the works, as now. This needs the embedding model.
4. **What links them**, and keep the answer with the walk.

No step needs a language model today, so none is asked. If one is added later, such as a sentence on
why a work matters, it follows the rule for explanations: ahead only when a server answers, kept, and
never asked twice.

### 7.2 Where it is kept

In the library's own database (`connections/connections.sqlite`), by paper, where the walks are kept
now. It is **not** written into the PDF: the person's original file is never changed. It stays while
the app is closed, and goes where the library folder goes. A new walk, or walking on from a work,
makes the links of that walk again.

### 7.3 When it runs

- When a paper's profile is ready, and at the start of the app for papers read earlier. The work
  belongs beside `prepare_ahead` in `engines/connections/facade/src/prepare.rs`.
- One paper at a time, after the reading and the map. What a person asks for goes first.
- If a person opens Discover for the paper being walked, the window shows that walk's progress and
  fills when it is done. The same walk is never made twice.
- It goes on where it stopped after a restart, since what is kept is not made again.
- It waits when the battery is low, by the rule Knowledge already has for its own background work.

### 7.4 What must not happen

- **Nothing is sent without permission.** It runs only when the person has allowed scholarly sources,
  and never for a paper kept offline. The place where they allow it should say that papers are also
  looked up ahead: today a request follows a press of a button, and this changes that.
- **The sources are not flooded.** One paper at a time, through Knowledge's client with its limits. A
  few failures in a row end it for this run. A large library is walked over time, not at once.
- **No failure is shown for work nobody asked for.** The person can still press the button.

### 7.5 Tests

- With sources allowed, a profiled paper gets a walk and its links without being asked, and opening
  Discover then sends nothing.
- With sources off, or for a paper kept offline, nothing is sent.
- A person's request during the walk of the same paper makes one walk, not two.
- Repeated failures stop it; a restart goes on with the papers that are left.

### 7.6 To decide

- Whether background lookups are on for everyone who has allowed sources, or are a setting of their
  own. Proposed: on, and said clearly where sources are allowed.
- How old a kept walk may get before it is made again. Proposed: never by itself; *Discover again* stays
  the person's choice.

## 8. Order of the work

1. Problems 5 and 6, then 1: small, separate, and felt at once.
2. Problem 2, with a test for each reason to make the map again.
3. Problem 3, then 4: they shorten the first reading of a paper, and Discover uses the same model.
4. Problem 7, last: it stands on the faster embedding.

Each step changes its contract first (`engines/connections/CONTRACT.md`; Knowledge's for problem 4),
and is measured again on a copy of the same library, with the numbers written here.

## 9. Not known yet

- The opening time in the app after problems 1 and 2, and the preparation time after 3 and 4.
- How many requests a background walk takes per paper once the bibliography is matched first.
- How this behaves on macOS and Linux, and on a slower computer.
