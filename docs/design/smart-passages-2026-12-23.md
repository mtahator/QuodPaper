# Passages that keep their meaning whole

Status: **built** (agreed 2026-12-23, section 8). The code is in `pages.rs`, `blocks.rs` and `passage.rs` of
`engines/knowledge/core/src`. Section 2 tells how it was before.

A paper is cut into passages of about 700 characters. Search finds passages, the model reads them, and
an answer cites them. A passage that stops in the middle of a sentence, an equation or a table loses
its meaning in all three.

## 1. The rule

- A passage ends where a thought ends: best after a paragraph, else after a sentence. Never inside a
  sentence, an equation or a table row.
- What explains stays with what is explained: an equation with the sentence before it and the "where …"
  after it, a table with its caption and header, a heading with its text.
- Size is a wish, wholeness is the rule: 400 to 1 000 characters, aiming at 700.
- The text stays the paper's own, word for word, so that a cite can still be shown on its page.

## 2. Today

`engines/knowledge/core/src/split.rs` (sections) and `passage.rs` (passages). Whole sentences are gathered
until 700 characters are reached; the last one is repeated in the next passage. "Fig. 3" and "et al." end
no sentence. 13 sample papers, 947 passages, counted by a script, so about:

| What | Found | Why |
|---|---|---|
| Passages that stop in the middle of something | 26 | sentences are found page by page, so one that runs over a page end is cut there; tables and code have no full stops |
| … of these beside a formula | 8 | an equation is plain text to the splitter |
| Tables cut in two | 7 | the second half has no header |
| Passages over 1 500 characters | 11 | a table without full stops is one long "sentence" |
| Next passage starts with the last sentence again | 569 of 684 | works; a sentence of 350 characters or more is not repeated |

Two more, not counted: paragraphs are not looked at at all, and a page number can stand in the middle of a
sentence ("… for each level of sensor noise 22 Figure 8"). Running heads and feet are already taken out, but
some are missed. The contract of Knowledge says that a sentence is never cut; at the end of a page that is
not true today.

The search model reads at most 512 tokens. `fix/long-passages` keeps one long passage from costing a paper
all its vectors, but the end of that passage is still not seen by the search by meaning.

## 3. One home

No new engine and no new model.

- **Document** already knows where paragraphs, equations, captions, lists and tables are
  (`document.objects`), the rows of a table (`document.table`) and running heads and feet
  (`document.furniture`). Knowledge only has to ask.
- **Knowledge** cuts: `core/src/split.rs` and `passage.rs` stay the only place, pure and without a model.
- Without the layout model, or before a paper is prepared, text rules do what they can (section 4, "By
  text alone"). Search never waits for the preparation.

## 4. How a paper is cut

1. **Join the pages.** Heads and feet are taken out first, as now, and the page numbers that are missed today. When a page ends without the end
   of a sentence, the text goes on with the first body text of the next page. A figure or table that
   stands between the two is set aside and becomes a passage of its own.
2. **Make blocks.** Each block is a paragraph, an equation, a table, a caption, a list or code.
3. **Bind.** An equation is bound to the sentence that leads to it and to the one that explains it ("where",
   "with", "here", "in which"). A caption is bound to its table or figure.
4. **Gather.** Blocks are added until about 700 characters. A paragraph that would go over 1 000 is cut
   between two sentences, never inside a bound group.
5. **Tables** are cut between rows. Each part starts with the caption and the header row.
6. **Too long for the search model** (512 tokens): a passage is cut in two at the best place inside it. If
   one sentence alone is too long, it is cut at a semicolon, then a comma, then a space.
7. **Repeat** the last sentence in the next passage only when a paragraph was cut. Between two whole
   paragraphs nothing is lost, and repeating costs room in the evidence.

| | With objects | By text alone |
|---|---|---|
| Paragraph | from Document | an empty line, or a short last line followed by an indented one |
| Equation | from Document | a line mostly of signs, or one that ends in "(7)" |
| Table | from Document, with rows | lines mostly of numbers, one after the other |

## 5. What it touches

- **The index is made again once.** `CHUNKER` goes from 4 to 5 and old passages are replaced as today. It
  goes into the release notes, together with the one that is already due.
- **After preparation.** A paper indexed before its objects were known is cut again when
  `document.prepared` comes, once, in the background.
- **Repeated headers and captions** do not stand at that place in the paper. They are kept apart from the
  passage's own text, so that places on the page and quotes stay exact.
- **Numbers.** The check of an answer reads the cited passage. A table part with its header makes it surer,
  but the check must be measured again.
- **Digest.** It is cut by the same `split.rs`. Sentences joined over pages change its sections a little, so
  the summaries are compared too; the rest of the work is in `passage.rs` alone.
- **Saved chats.** A cite keeps its page, its lines and its words, so it still opens at the right place. It
  also keeps the number of its passage, which can mean another passage after a new cutting: whatever uses
  that number is checked in step 1.
- **Not touched:** how the search ranks, and what is stored of a paper besides the index.

## 6. How we know it is better

Same papers and questions before and after, with Qwen3-4B and `e5-small-v2` together:

| Measure | Before | Wanted | After |
|---|---|---|---|
| Passages that stop in the middle of something | 77 of about 3 020 (27 papers) | few | 43 of 2 938 by text alone |
| Passages over 1 000 characters | 171 (after step 1) | few | 45 |
| Words of a paper lost | 0 | 0 | 0, by text alone (27 papers) and once prepared (25 papers) |
| Number questions right / refused | 24 of 24 / 4 of 4 | the same | 24 of 24 / 4 of 4 |
| Ordinary questions: words / page / refused | 53 / 52 of 55, 9 of 9 | not fewer | 52 / 54 of 55, 9 of 9 |
| Text to embed for a paper | 1.85 million characters (25 papers, after step 1) | at most a tenth more | 1.67 million at first, and 0.24 million more when it is cut again: 3 % more in all |

Two number questions first became worse and are right again. In one, a heading lay over two columns, so the
table was read with two years in one cell; in the other, the lines of a table stood in the evidence beside its
cells, and the model took a number from a figure. The test had counted both as right, because the right number
stood somewhere before a wrong final answer; it now looks at the final answer too. The runs before the change
were counted the looser way. Of the ordinary questions, one is answered right in some runs and not in others.

The bad ends left are mostly lists of references and authors, printed code, labels of figures and badly read scans.
Passages that did not change keep their vectors when a paper is cut again. In a debug build, five papers took about
4.6 s each to index, and about 1.7 s each for the second cut (1.2 s measured, the new vectors reckoned); a release
build was not timed. All answers were measured with one model only; other models are still to be tried.

The first three become a test over the sample papers, so that they cannot grow again unseen. If the
answers get worse, the step that did it is taken back.

## 7. Steps

Each is useful alone, and is measured before the next.

1. **Built.** The count of bad cuts as a test. Join the pages; heads, feet and page numbers out of sentences.
   In all 27 sample papers: about 320 sentences made whole; passages that stop in the middle of something
   from 77 to 49 of about 3 020. Those left are mostly tables, formulas, code and title pages (steps 2 and 3).
   About one join in forty is wrong, nearly always a heading or a label joined to the text after it.
   Answers with the real model, before and after: expected words 53 and 54 of 55, the right page 52 and 53 of
   55, numbers 24 and 24 of 24, refused numbers 4 and 4 of 4, **refused questions 9 and 8 of 9**. The one lost
   ("How many patients took part in the clinical trial?") is lost every time, five of five: the answer is a
   true sentence on something else (25 000 training points), marked as unsupported. **Mended** by asking the
   model whether such an answer is about what was asked (`chat.on_question`): refused 9 of 9 again, five of five.
   With it: right page 53, expected words 51, numbers 24 of 24, refused numbers 3 of 4. The lower two come from
   the model answering differently each time: asked again, the three questions changed most had the words in 18 of
   24 answers without the mending and 20 of 24 with it. "What error does a Vision Transformer reach on the Burgers
   equation?" was refused only now and then before step 1 too (3 of 5; after it 2 of 4; with the mending 0 of 4). Open.
   The run took about a tenth longer (979 s against 859 s); the cause was not looked for.
   Mended in step 5.
2. **Built.** Paragraph ends, and equations bound to their sentences (`core/src/blocks.rs`). Paragraphs are
   known from where the lines stand on the page.
3. **Built.** Tables by rows, with caption and header (`Passage.lead`). A paper not prepared yet is cut by its
   text, and cut again at `document.prepared`. Printed code stays in the text around it: taken as rows, it fell
   into many tiny passages.
4. **Built.** A passage has at most about 480 tokens; one longer sentence is cut at a semicolon, a comma or a space.
5. **Built.** `CHUNKER = 5`, the release notes, and the whole measured (section 6). Measuring found three faults,
   which are mended:
   - A table was given to the model twice, as a line of numbers and cell by cell, and the model took the wrong
     column from the line (3 of 5 answers to one question). Now the cells stand in place of the line.
   - The Vision Transformer question: code now looks whether a name in the question stands anywhere in the paper,
     and tells the model that checks the answer. Refused 7 of 7.
   - The new check refused a right answer about the limits of a study ("the baseline does not include current
     policies"). It is now asked only when the answer says that the *paper* does not give something.

The version of the index goes up once, at the end, so that a person's papers are indexed again only once.

## 8. Decided (2026-12-23)

1. **Size:** 400 to 1 000 characters, aiming at 700. Larger passages keep more together, but fewer of them
   fit in what a small model can read.
2. **Before the preparation** a paper can be searched at once; it is cut again when it is prepared.
3. **`fix/long-passages` goes first**, after a review and as its own pull request. It stays as the safety
   net under step 4.
