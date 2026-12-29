//! Ligatures whose characters were lost (plan 0.3.2, point 21).
//!
//! A font may draw "fi" as one shape and not say which letters it stands for. The text then holds
//! a control character or an unknown one in its place, and `PDFium` tells U+0002 where it
//! also tells a hyphen at a line's end: "ef\u{2}cacy" was taken for a broken word and read as
//! "efcacy". The letters are put back only when exactly one ligature makes an English word of
//! what stands there; everything else stays as it was found.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// A character and its box on the page.
pub(crate) type Item = (char, Option<[f32; 4]>);

/// The ligatures fonts have a shape of their own for.
const LIGATURES: [&str; 5] = ["ffi", "ffl", "ff", "fi", "fl"];
/// At most so many lost characters in one word.
const MOST: usize = 2;

/// Words with a ligature; `*` stands for an ending ([`ended`]), and [`BEFORE`] are the beginnings
/// a word may have. "flat" and "fiat" differ in the ligature alone: both are here, so neither is
/// chosen.
const WORDS: &str = "
affair* affect* affidavit* affiliat* affine affinit* affirm* affix* afflict* affluen* afford*
afforest* afforestat* aflatoxin* afloat airflow* amplifi* artific* backfill* baffl* beautifi*
benefic* benefit* biodiversifi* biofilm* bluff* briefl* buffer* buffet* butterfl* calcifi*
certifi* chauffeur* chiffon* clarifi* classifi* codifi* coefficient* coffee* coffin* confid*
config* configur* configurat* confin* confirm* confisc* conflat* conflict* confluen* crossflow*
cutoff* deafforest* deficienc* deficient* deficit* defin* definit* deflagrat* deflat* deflect*
denitrifi* desertifi* detoxifi* diff diffeomorph* differ* differenti* differentiat* diffic*
difficult* diffract* diffs diffus* diffusiv* dignifi* disqualifi* diversifi* dragonfl* effect*
effervesc* efficac* efficienc* efficient* effluent* effort* effus* electrifi* emulsifi* esterifi*
exemplifi* falsifi* fiasco* fiat fiber* fibre* fibril* fibrin* fibroblast* fibrosis fibrous
fiction* fictitious fidelit* field* fierc* fifteen* fifth* fifty fight* figs figur* filament* file
filed files filing fill* film* filt* filter* filtrat* final* finaliz* financ* financi* find
finder* finding* finds fine finely fineness finer fines finesse finest finetun* finger* finish*
finit* fire* firing* firm* firmware first* fiscal* fish* fisher* fission* fissure* fist fit
fitness fits fitted fitter* fitting* five* fix fixe* fixing fixture* flag* flagg* flam* flammab*
flank* flap* flapp* flare* flash* flask* flat flatly flatness flats flatt* flatten* flavo*
flavonoid* flavor* flavour* flaw* flee* flesh* flew flex* flexib* flexibilit* flexibl* flexur*
flick* flicker* flight* flip* flipp* float* floccul* flock* flood* floodplain* floor* flop flops
flora* floral flotation flour* flourish* flow flowed flower* flowfield* flowing flown flowrate*
flows fluctuat* flue fluenc* fluent* fluff* fluid* fluidiz* fluores* fluoresc* fluorescen*
fluorid* fluorin* fluoropho* flush* flute* flutter* fluvial flux* fly flying flywheel* fortifi*
fulfil* fulfill* gasifi* giraffe* graffit* griffin* humidifi* identifi* indemnifi* infinit*
infinitesimal* infirm* inflam* inflammat* inflammator* inflat* inflation* inflect* inflex*
inflict* inflow* influenc* influenti* influenza* influx* intensifi* justifi* landfill* layoff*
liquefi* magnifi* magnific* microfib* microfiltrat* microfluidic* minefield* misclassifi*
misspecifi* modifi* multifidelit* mummifi* nanofib* nanofluid* nitrifi* notifi* nullifi* off
offer* office* offici* offline offload* offs offset* offsett* offshoot* offshore offside
offspring* outfit* outflow* overfill* overfit* overfitt* overflow* pacifi* paraffin* payoff*
personifi* petrifi* playoff* prefix* proficient* profil* profit* profitab* purifi* qualifi*
quantifi* ramifi* ratifi* reaffirm* reafforest* rectifi* refill* refin* refit* refitt* reflect*
reflectanc* reflex* reflow* reflux* reunifi* ruffl* runoff* sacrifi* sacrific* satisfi* scaffold*
scientific* semifinal* sheriff* shuffl* signifi* signific* simplifi* solidifi* specifi* specific*
staff* starfish* stiff* stiffen* stratifi* stuff* subfield* subfigur* suffer* suffic* sufficienc*
sufficient* suffix* suffocat* suffrag* sulfid* sunflower* superfici* superfluid* superfluous
swordfish takeoff* tariff* tensorflow terrifi* testifi* tradeoff* traffic* trafficking transfix*
typifi* underfit* underfitt* underfloor underflow* unifi* verifi* versifi* waffl* warfighter*
waterflood* wildfir* wildflower* workflow*
";

/// Endings of words.
const ENDINGS: &str = "
ability able ably al ally ance ances ancy ant ants ary ation ations ator ators c cally cation
cations d e ed ence ences ency ent ents er ers es est ful ial ially ic ical ics ied ier ies ing
ings ion ional ions ise ised ising ism ist ists ite itely ities ition itions itive ity ive ively
ize ized izes izing less ly ment ments ness or ors ous ously r s y
";

/// Beginnings a word of the list may have before it.
const BEFORE: [&str; 13] = [
    "un", "in", "non", "re", "de", "dis", "mis", "over", "under", "multi", "sub", "bio", "pre",
];

struct Known {
    whole: HashSet<&'static str>,
    stems: HashSet<&'static str>,
    endings: Vec<&'static str>,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    let (stems, whole): (Vec<_>, Vec<_>) = WORDS.split_whitespace().partition(|w| w.ends_with('*'));
    Known {
        whole: whole.into_iter().collect(),
        stems: stems.iter().map(|w| w.trim_end_matches('*')).collect(),
        endings: ENDINGS.split_whitespace().collect(),
    }
});

impl Known {
    /// Whether what follows a stem is at most `most` endings.
    fn ended(&self, rest: &str, most: usize) -> bool {
        rest.is_empty()
            || most > 0
                && self.endings.iter().any(|e| {
                    rest.strip_prefix(e)
                        .is_some_and(|r| self.ended(r, most - 1))
                })
    }

    fn word(&self, w: &str, upto: usize) -> bool {
        self.whole.contains(w)
            || (upto.max(4)..=w.len()).any(|n| {
                w.split_at_checked(n)
                    .is_some_and(|(s, rest)| self.stems.contains(s) && self.ended(rest, 2))
            })
    }

    /// Whether `w` is a word of the list whose stem holds the letters before `upto`.
    fn has(&self, w: &str, upto: usize) -> bool {
        self.word(w, upto)
            || BEFORE.iter().any(|b| {
                w.strip_prefix(b)
                    .is_some_and(|r| upto > b.len() + 1 && self.word(r, upto - b.len()))
            })
    }
}

/// Whether a character stands for a shape the font does not name.
fn lost(c: char) -> bool {
    matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}'
        | '\u{fffd}' | '\u{e000}'..='\u{f8ff}')
}

/// Whether two characters stand on one line.
fn beside(a: Option<[f32; 4]>, b: Option<[f32; 4]>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let h = (a[3] - a[1]).min(b[3] - b[1]);
    a[3].min(b[3]) - a[1].max(b[1]) > h * 0.5 && b[0] >= a[0]
}

/// The ligatures for the lost characters of a word, when one choice alone makes a word.
fn letters(word: &[char]) -> Option<Vec<&'static str>> {
    let holes = word.iter().filter(|&&c| lost(c)).count();
    if holes == 0 || holes > MOST || word.len() < holes + 2 {
        return None;
    }
    let mut found = None;
    for n in 0..LIGATURES.len().pow(u32::try_from(holes).ok()?) {
        let (mut n, mut w, mut upto) = (n, String::new(), 0);
        let mut chosen = vec![];
        for &c in word {
            if lost(c) {
                let l = LIGATURES[n % LIGATURES.len()];
                n /= LIGATURES.len();
                w.push_str(l);
                chosen.push(l);
                upto = w.len();
            } else {
                w.extend(c.to_lowercase());
            }
        }
        if KNOWN.has(&w, upto) && found.replace(chosen).is_some() {
            return None;
        }
    }
    found
}

/// The characters of a page with lost ligatures put back, each letter with its share of the box.
/// U+0002 is a hyphen at the end of a line; within one it is a lost shape, and becomes U+FFFD
/// when its letters are not certain.
pub(crate) fn mended(mut items: Vec<Item>) -> Vec<Item> {
    for i in 0..items.len() {
        if items[i].0 != '\u{2}' {
            continue;
        }
        let within = i > 0
            && items[i - 1].0.is_alphabetic()
            && items
                .get(i + 1)
                .is_some_and(|n| n.0.is_alphabetic() && beside(items[i].1, n.1));
        // A word may begin with it.
        let begins = items
            .get(i + 1)
            .is_some_and(|n| n.0.is_lowercase() && beside(items[i].1, n.1))
            && (i == 0 || !items[i - 1].0.is_alphabetic());
        items[i].0 = if within || begins {
            '\u{fffd}'
        } else {
            '\u{ad}'
        };
    }
    if !items.iter().any(|i| lost(i.0)) {
        return items;
    }
    // The words with a lost shape: where they stand, and the letters that make a word of them.
    let mut words = vec![];
    let mut i = 0;
    while i < items.len() {
        let word = |c: char| c.is_alphabetic() || lost(c);
        let n = items[i..].iter().take_while(|x| word(x.0)).count();
        let chars: Vec<char> = items[i..i + n].iter().map(|x| x.0).collect();
        let shapes = chars.iter().filter(|c| lost(**c)).count();
        // One letter beside a lost sign is notation.
        if shapes > 0 && n >= shapes + 2 {
            words.push((i, letters(&chars), chars));
        }
        i += n.max(1);
    }
    // A shape that makes no word in most places is no ligature: a letter of the font was lost,
    // and "ba?ed" is "based", not "baffled".
    let mut votes: HashMap<char, (usize, usize)> = HashMap::new();
    for (_, found, chars) in &words {
        for c in chars.iter().filter(|c| lost(**c)) {
            let v = votes.entry(*c).or_default();
            v.0 += usize::from(found.is_some());
            v.1 += 1;
        }
    }
    let sure = |c: char| votes.get(&c).is_some_and(|v| v.0 * 2 > v.1);
    let mut put: HashMap<usize, &'static str> = HashMap::new();
    for (at, found, chars) in words {
        let shapes = chars.iter().enumerate().filter(|(_, c)| lost(**c));
        if let Some(found) = found
            && shapes.clone().all(|(_, c)| sure(*c))
        {
            put.extend(shapes.zip(found).map(|((k, _), l)| (at + k, l)));
        }
    }
    let mut out = Vec::with_capacity(items.len() + 2 * put.len());
    for (i, (c, b)) in items.into_iter().enumerate() {
        match put.get(&i) {
            Some(l) => out.extend(shared(l, b)),
            None => out.push((c, b)),
        }
    }
    out
}

/// The letters of a ligature side by side in its box.
#[allow(clippy::cast_precision_loss)] // two or three letters
fn shared(letters: &'static str, b: Option<[f32; 4]>) -> impl Iterator<Item = Item> {
    let n = letters.len() as f32;
    letters.chars().enumerate().map(move |(k, c)| {
        let at = |k: f32, b: [f32; 4]| b[0] + (b[2] - b[0]) * k / n;
        let k = k as f32;
        (c, b.map(|b| [at(k, b), b[1], at(k + 1.0, b), b[3]]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of text, each character 5 wide and 8 high.
    fn page(text: &str) -> Vec<Item> {
        let (mut x, mut y) = (0.0, 0.0);
        text.chars()
            .map(|c| {
                if c == '\n' {
                    (x, y) = (0.0, y + 12.0);
                    return (c, None);
                }
                x += 5.0;
                (c, Some([x - 5.0, y, x, y + 8.0]))
            })
            .collect()
    }

    fn read(text: &str) -> String {
        mended(page(text)).iter().map(|i| i.0).collect()
    }

    #[test]
    fn a_lost_ligature_is_put_back_when_one_makes_a_word() {
        for (lost, whole) in [
            ("the ef\u{2}cacy of a drug", "the efficacy of a drug"),
            ("signi\u{2}cantly di\u{3}erent", "significantly different"),
            ("a \u{2}eld and a \u{0}ow", "a field and a flow"),
            (
                "It ine\u{fffd}ciently o\u{fffd}ers",
                "It inefficiently offers",
            ),
            ("Bio\u{2}lms were una\u{4}ected", "Biofilms were unaffected"),
            ("work\u{e001}ow; pro\u{2}les", "workflow; profiles"),
            ("\u{2}ve \u{2}rst \u{2}ndings", "five first findings"),
        ] {
            assert_eq!(read(lost), whole);
        }
    }

    #[test]
    fn what_is_not_certain_stays() {
        for (found, kept) in [
            // A name, notation, a word two ligatures make.
            ("P\u{3}ster said", "P\u{3}ster said"),
            (
                "cos\u{10}\u{3c0}x and x\u{0}y",
                "cos\u{10}\u{3c0}x and x\u{0}y",
            ),
            ("a \u{3}at rule", "a \u{3}at rule"),
            ("O \u{fffd} T", "O \u{fffd} T"),
            ("feld and fow", "feld and fow"),
            // Within a line it is no hyphen, and must not go unseen.
            ("Ho\u{2}er said", "Ho\u{fffd}er said"),
        ] {
            assert_eq!(read(found), kept);
        }
    }

    #[test]
    fn a_letter_that_was_lost_is_no_ligature() {
        // "based", "cases", "used", "this", "was", "wave".
        let t = "ba\u{3}ed on ca\u{3}es u\u{3}ed in thi\u{3} wave";
        assert_eq!(read(t), t);
    }

    #[test]
    fn a_hyphen_at_the_end_of_a_line_stays_a_hyphen() {
        assert_eq!(
            read("the \u{2}rst propa\u{2}\ngation"),
            "the first propa\u{ad}\ngation"
        );
        // PDFium leaves the line end out.
        let mut p = page("propa\u{2}\ngation");
        p.retain(|i| i.0 != '\n');
        let t: String = mended(p).iter().map(|i| i.0).collect();
        assert_eq!(t, "propa\u{ad}gation");
        assert_eq!(read("some words\u{2}"), "some words\u{ad}");
    }

    #[test]
    fn every_letter_has_its_share_of_the_box() {
        let m = mended(page("ef\u{2}cacy"));
        let at: Vec<_> = m.iter().map(|i| i.1.unwrap()).collect();
        assert_eq!(m.len(), "efficacy".len());
        assert_eq!(at[2], [10.0, 0.0, 12.5, 8.0]);
        assert_eq!(at[3], [12.5, 0.0, 15.0, 8.0]);
        assert_eq!(at[4], [15.0, 0.0, 20.0, 8.0]);
    }
}
