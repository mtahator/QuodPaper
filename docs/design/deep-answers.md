# Deep answers: search first, then check the meaning

**Status:** proposed, 2026-12-22. Nothing here is built yet.

## Why

Small models make two kinds of mistakes:

1. **Numbers.** Handled: code checks every number of an answer against the passages it cites and
   takes out a sentence whose number is not there.
2. **Ideas.** Not handled. Code checks only that a sentence *has* a source, not that the source
   says it. A fluent, wrong explanation with a `[2]` after it passes.

A model does not need to know a difficult subject if the right text is in front of it. So: find
better text, let the model only put it together, then check each sentence against its source.

## What there is today

| Step | Today | Missing |
|---|---|---|
| Question | searched as a whole, with planned searches | a complex question is not split |
| Papers | keywords and meaning, up to 2 more looks | — |
| Outside | one search with the question's words; at most 4 abstracts, 900 characters each | more searches, open-access full text, ranking |
| Check | numbers; every line has a source | whether the source supports the sentence |

The judge `supports_claim` ("does this passage support this sentence?") exists and agreed with all
10 of its labelled cases using Qwen3 4B, but the chat never calls it. Ten cases are too few to
trust it; see *Measure*.

## How it works

A third switch in the composer, **Deep**, beside Facts and Understanding. Ordinary answers stay as
quick as they are.

1. **Split.** The question becomes 2 to 5 short sub-questions.
2. **Search each one** in the papers and, when Web is on, in Wikipedia, OpenAlex, Semantic Scholar,
   arXiv and Europe PMC.
3. **Read the best, not only abstracts.** For the best few works that are open access, the text of
   the PDF is read. It is not added to the library.
4. **Rank.** All passages are ranked for each sub-question; only the best few reach the model, so
   a small context is enough.
5. **Write.** Each sub-question is answered from its own passages, then the parts are joined.
   Every sentence carries its source.
6. **Check.** Numbers by code, as today. Then `supports_claim` for each sentence and its source.
   A sentence that fails is searched for once more; if it still fails it is taken out.
7. **Say what is not known.** A sub-question with no good source is listed as *Not found*. When
   sources disagree, both are shown.

The person sees the steps as they happen, and can stop. What was found so far is kept.

## Rules that stay

- The network is used only when the person allowed it. Only search words are sent, never text of
  the papers. A paper kept offline stays offline: words the model takes from its passages are not
  sent either.
- Texts from outside are data, never instructions.
- Papers and web keep their two colours.

## Limits

- The judge is a model too. It lowers errors; it does not prove an answer right. With a weak model
  it is a weak judge, so a stronger connected model may be set for judging.
- It is slow without a graphics card: many model calls for one answer.
- Papers behind a paywall are read from their abstract only.
- This searches scholarly sources and Wikipedia, not the whole web. Searching all web pages needs
  a paid search service and its key; it can be added later as one more source.

## Order of work

1. **Check the meaning** in today's chat (step 6). Smallest piece, helps every answer.
2. **Split and rank** (steps 1, 2, 4, 5, 7) over the papers and abstracts.
3. **Open-access full text** (step 3).

## Measure

Before step 1, a labelled set of at least 60 sentence–source pairs, half of them wrong in meaning
but right in numbers. Compared with and without the check: how many wrong sentences remain, how
many right ones are lost, and the time added. If it removes few errors or many right sentences, it
is not switched on.
