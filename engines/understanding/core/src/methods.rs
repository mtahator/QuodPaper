//! How a study was done (plan 2026-12-12 C8; P1.M7.UND.1): sample size, design, software and
//! versions, reference genome, hardware, statistical model and the correction for multiple
//! comparisons — found by code, each with the sentence it stands in. What code does not find may be
//! asked of the language model, and a line it gives is kept only when its quote stands in the paper.

use std::sync::LazyLock;

use regex::Regex;

/// What a line of the methods card says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    /// How many were studied ("N = 1,204", "312 patients").
    SampleSize,
    /// The study design ("randomized controlled trial", "cohort study").
    Design,
    /// The data used (asked of the model only).
    Data,
    /// Software with its version ("R 4.2.1").
    Software,
    /// A reference genome (`GRCh38`).
    ReferenceGenome,
    /// Hardware ("NVIDIA A100 GPUs").
    Hardware,
    /// The statistical model or test.
    StatisticalModel,
    /// The correction for multiple comparisons.
    Correction,
}

impl Field {
    /// Every field, in the order of the card.
    pub const ALL: [Self; 8] = [
        Self::SampleSize,
        Self::Design,
        Self::Data,
        Self::Software,
        Self::ReferenceGenome,
        Self::Hardware,
        Self::StatisticalModel,
        Self::Correction,
    ];

    /// The name in the contract.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::SampleSize => "sample_size",
            Self::Design => "design",
            Self::Data => "data",
            Self::Software => "software",
            Self::ReferenceGenome => "reference_genome",
            Self::Hardware => "hardware",
            Self::StatisticalModel => "statistical_model",
            Self::Correction => "correction",
        }
    }

    /// The field of a contract name.
    #[must_use]
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == s)
    }
}

/// A line found in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What it says.
    pub field: Field,
    /// What it is, as printed ("N = 1,200", "R 4.2.1", `GRCh38`).
    pub value: String,
    /// The sentence it stands in, word for word.
    pub quote: String,
    /// Where the quote begins (characters of the text).
    pub at: usize,
}

/// At most this many lines of one field.
const PER_FIELD: usize = 4;
/// Longest quote kept (characters); a longer sentence is cut around the value.
const QUOTE: usize = 320;

fn re(s: &str) -> Regex {
    Regex::new(s).unwrap_or_else(|_| unreachable!())
}

static PATTERNS: LazyLock<Vec<(Field, Regex)>> = LazyLock::new(|| {
    vec![
        (Field::SampleSize, re(r"\b[Nn]\s*=\s*\d[\d,]*\b")),
        (
            Field::SampleSize,
            re(
                r"\b\d[\d,]*\s+(?:participants|patients|subjects|respondents|individuals|volunteers|children|adults|women|men|households|firms|mice|rats|animals|donors|samples|cases|controls)\b",
            ),
        ),
        (
            Field::Design,
            re(
                r"(?i)\b(?:(?:double|single|triple)[- ]blind(?:ed)?,?\s+)?(?:randomi[sz]ed(?:,?\s+(?:controlled|placebo-controlled|clinical))*\s+trial|(?:prospective|retrospective)\s+(?:cohort|observational|longitudinal)\s+study|(?:cohort|case[- ]control|cross[- ]sectional|longitudinal|observational)\s+study|systematic\s+review|meta-analysis|difference-in-differences|regression\s+discontinuity|natural\s+experiment|quasi-experiment(?:al)?(?:\s+design)?)\b",
            ),
        ),
        (
            Field::Software,
            re(
                r"\b(?:R|Python|MATLAB|Stata|SPSS|SAS|Julia|PyTorch|TensorFlow|JAX|scikit-learn|NumPy|SciPy|pandas|lme4|brms|Stan|GraphPad Prism|Prism|Excel|ImageJ|Fiji|FSL|SPM\d*|FreeSurfer|AFNI|GROMACS|LAMMPS|Gaussian|ORCA|COMSOL|ANSYS|OpenFOAM|Seurat|Scanpy|DESeq2|edgeR|limma|STAR|HISAT2|Bowtie2|BWA|GATK|Samtools|PLINK|CellRanger|Cell Ranger)\s*(?:\(\s*)?(?:version|ver\.|v\.?)?\s*\d+(?:\.\d+){1,3}[a-z]?\b",
            ),
        ),
        (
            Field::ReferenceGenome,
            re(
                r"\b(?:GRCh3[78](?:\.p\d+)?|GRCm3[89]|hg19|hg38|mm10|mm39|T2T-CHM13(?:v\d(?:\.\d)?)?|CHM13|GRCz11|dm6|ce11|TAIR10|rn6|rn7)\b",
            ),
        ),
        (
            Field::Hardware,
            re(
                r"\b(?:NVIDIA\s+)?(?:(?:Tesla|GeForce|Quadro)\s+)?(?:A100|H100|H200|V100|P100|T4|L4|L40S?|A6000|A40|K80|RTX\s?\d{4}(?:\s?Ti)?|GTX\s?\d{3,4}(?:\s?Ti)?|TITAN\s\w+)(?:\s+(?:GPUs?|\(\d+\s?GB\)))?|\bTPU\s?v\d\w*|\b\d+\s?(?:GB|TB)\s+(?:of\s+)?(?:RAM|memory)\b",
            ),
        ),
        (
            Field::StatisticalModel,
            re(
                r"(?i)\b(?:(?:generali[sz]ed\s+)?linear\s+mixed(?:[- ]effects?)?\s+models?|mixed[- ]effects?\s+(?:logistic\s+|linear\s+)?(?:models?|regression)|generali[sz]ed\s+(?:linear|additive)\s+models?|(?:multivariable\s+|multivariate\s+|multinomial\s+|ordinal\s+)?logistic\s+regression|Cox\s+(?:proportional[- ]hazards\s+)?(?:models?|regression)|Poisson\s+regression|negative\s+binomial\s+(?:regression|models?)|(?:two|one|three)[- ]way\s+(?:repeated[- ]measures\s+)?ANOVA|repeated[- ]measures\s+ANOVA|ANCOVA|ANOVA|(?:paired|unpaired|two-sample|Welch'?s?)\s+t[- ]tests?|Mann[–-]Whitney(?:\s+U)?(?:\s+tests?)?|Wilcoxon\s+(?:signed[- ]rank|rank[- ]sum)\s+tests?|Kruskal[–-]Wallis(?:\s+tests?)?|chi[- ]squared?\s+tests?|Fisher'?s\s+exact\s+tests?|Kaplan[–-]Meier|(?:OLS|ordinary\s+least\s+squares)(?:\s+regression)?|instrumental\s+variables?|two[- ]stage\s+least\s+squares|fixed[- ]effects?\s+(?:regression|models?)|Bayesian\s+(?:hierarchical\s+)?(?:models?|regression))\b",
            ),
        ),
        (
            Field::Correction,
            re(
                r"(?i)\b(?:Bonferroni(?:[- ]corrected|\s+correction)?|Benjamini[–-]Hochberg(?:\s+(?:procedure|correction|method))?|false\s+discovery\s+rate|FDR|family[- ]?wise\s+error(?:\s+rate)?|FWER?|Holm(?:[–-]Bonferroni)?(?:\s+(?:correction|method))?|Šidák|Sidak|Tukey'?s?\s+(?:HSD|post[- ]hoc)(?:\s+tests?)?)\b",
            ),
        ),
    ]
});

/// Sentence boundaries around `at`: from after the last ". " before it to the next ". " after.
fn sentence(chars: &[char], start: usize, end: usize) -> (usize, usize) {
    let stop = |i: usize| {
        matches!(chars.get(i), Some('.' | '?' | '!' | ';'))
            && chars.get(i + 1).is_none_or(|c| c.is_whitespace())
            // "e.g.", "Fig. 2", "et al.", "v. 2" are not the end of a sentence.
            && !chars.get(i.wrapping_sub(1)).is_some_and(|c| c.is_ascii_digit() || *c == '.')
            && !chars.get(i + 2).is_some_and(|c| c.is_ascii_digit() || c.is_lowercase())
    };
    // A paragraph break ends a sentence too; a single line break is only the end of a line.
    let paragraph = |i: usize| chars[i] == '\n' && chars.get(i + 1) == Some(&'\n');
    let mut a = start;
    while a > 0 && !stop(a - 1) && !paragraph(a - 1) {
        a -= 1;
    }
    while a < start && chars[a].is_whitespace() {
        a += 1;
    }
    let mut b = end;
    while b < chars.len() && !stop(b) && !paragraph(b) {
        b += 1;
    }
    let b = (b + 1).min(chars.len());
    if b - a <= QUOTE {
        return (a, b);
    }
    // Too long: the words around the value.
    let half = QUOTE / 2;
    let a2 = start.saturating_sub(half).max(a);
    let b2 = (end + half).min(b);
    (a2, b2)
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every line code finds, in the order of the text, at most a few of each field and one of each
/// value.
#[must_use]
pub fn find(text: &str) -> Vec<Found> {
    let chars: Vec<char> = text.chars().collect();
    // Byte offset → character offset.
    let at_char = |byte: usize| text[..byte].chars().count();
    let mut out: Vec<(Found, usize)> = Vec::new();
    for (field, r) in PATTERNS.iter() {
        for m in r.find_iter(text) {
            let value = squash(m.as_str().trim_end_matches(['(', ' ']));
            if out.iter().filter(|(f, _)| f.field == *field).count() >= PER_FIELD
                || out
                    .iter()
                    .any(|(f, _)| f.field == *field && f.value.eq_ignore_ascii_case(&value))
            {
                continue;
            }
            let (s, e) = (at_char(m.start()), at_char(m.end()));
            let (a, b) = sentence(&chars, s, e);
            let quote = squash(&chars[a..b].iter().collect::<String>());
            out.push((
                Found {
                    field: *field,
                    value,
                    quote,
                    at: a,
                },
                s,
            ));
        }
    }
    out.sort_by_key(|(f, s)| (f.field, *s));
    out.into_iter().map(|(f, _)| f).collect()
}

/// Whether a quote stands in the text word for word (spaces and line breaks aside).
#[must_use]
pub fn stands_in(text: &str, quote: &str) -> bool {
    let q = squash(quote);
    q.chars().count() >= 12 && squash(text).contains(&q)
}

/// Where a quote stands (characters of the text), spaces aside.
#[must_use]
pub fn place_of(text: &str, quote: &str) -> Option<usize> {
    let words: Vec<&str> = quote.split_whitespace().collect();
    let first = *words.first()?;
    let chars: Vec<char> = text.chars().collect();
    let mut from = 0;
    while let Some(i) = text[char_to_byte(text, from)..].find(first) {
        let start = from + text[char_to_byte(text, from)..][..i].chars().count();
        let rest: String = chars[start..].iter().take(quote.len() * 2 + 32).collect();
        if squash(&rest).starts_with(&squash(quote)) {
            return Some(start);
        }
        from = start + 1;
    }
    None
}

fn char_to_byte(text: &str, ch: usize) -> usize {
    text.char_indices().nth(ch).map_or(text.len(), |(b, _)| b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const METHODS: &str = "Methods\n\nWe ran a double-blind randomized controlled trial in 12 clinics. In total, 1,204 participants were enrolled (N = 1,204), of whom 602 received the drug.\nReads were aligned to GRCh38 with STAR 2.7.10a and counted in R 4.2.1 (packages DESeq2 1.38.3 and lme4).\nWe fitted a linear mixed-effects model with clinic as a random effect; P values were adjusted with the Benjamini–Hochberg procedure (false discovery rate 5%). Models were trained on four NVIDIA A100 GPUs.";

    fn values(f: &[Found], field: Field) -> Vec<&str> {
        f.iter()
            .filter(|x| x.field == field)
            .map(|x| x.value.as_str())
            .collect()
    }

    #[test]
    fn every_line_of_a_methods_section() {
        let f = find(METHODS);
        assert_eq!(
            values(&f, Field::SampleSize),
            ["1,204 participants", "N = 1,204"]
        );
        assert_eq!(
            values(&f, Field::Design),
            ["double-blind randomized controlled trial"]
        );
        assert_eq!(values(&f, Field::ReferenceGenome), ["GRCh38"]);
        assert_eq!(
            values(&f, Field::Software),
            ["STAR 2.7.10a", "R 4.2.1", "DESeq2 1.38.3"]
        );
        assert_eq!(
            values(&f, Field::StatisticalModel),
            ["linear mixed-effects model"]
        );
        assert_eq!(
            values(&f, Field::Correction),
            ["Benjamini–Hochberg procedure", "false discovery rate"]
        );
        assert_eq!(values(&f, Field::Hardware), ["NVIDIA A100 GPUs"]);
        for x in &f {
            assert!(stands_in(METHODS, &x.quote), "{x:?}");
            assert!(x.quote.contains(&x.value), "{x:?}");
            assert_eq!(place_of(METHODS, &x.quote), Some(x.at), "{x:?}");
        }
        let n = f
            .iter()
            .find(|x| x.value == "N = 1,204")
            .map(|x| x.quote.as_str());
        assert_eq!(
            n,
            Some(
                "In total, 1,204 participants were enrolled (N = 1,204), of whom 602 received the drug."
            )
        );
    }

    #[test]
    fn words_alone_are_not_lines() {
        let f =
            find("The model in R was fast. We use Python for plots. Table 2 lists the N values.");
        assert!(values(&f, Field::Software).is_empty(), "{f:?}");
        assert!(values(&f, Field::SampleSize).is_empty(), "{f:?}");
        assert!(!stands_in(
            METHODS,
            "a quote that is not in the paper at all"
        ));
    }
}
