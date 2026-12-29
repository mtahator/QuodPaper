# Plan of 0.3.1: tables, and equations one can trust

Date: 2026-12-27. Branch: `feature/0.3.1`, started from `feature/equations`.
Status: **being built.** Nothing goes into `main` and nothing is released before the founder says so.

The founder's decisions behind this plan:

1. Everyday reading does not need a perfect formula: LaTeX-OCR stays the reader, free and on this computer.
2. *Enhance* is a button. It stands above the equations in **Contents** and on each equation.
3. When LaTeX is copied and is not proven, the app says so and offers *Enhance*. Without a suitable model it
   says how the LaTeX was read and that it may hold a mistake.
4. **Connections use proven formulas, those a model has looked at, and those the person edited or confirmed** (changed by the
   founder on 2026-12-28; before: proven ones only). With a model that is good enough the app enhances by itself while
   it builds. Any other reading of the app that is not proven has no part in the connections at all.
5. A wrong formula shown as right is worse than no formula.
6. A connected service does **everything** by default. *Custom* shows each kind of work with a line that explains
   it, and there is one token limit for a paper.

## 1. What 0.3.1 holds

| Part | State | Where |
|---|---|---|
| A. Tables: more are found, a question always gets an answer, remarks and intervals are read | built, not released | commits `42734a7` to `d00b731` |
| B. Equations: letter style, two picture sizes, *Sure* / *Compare with the page*, check with a chosen model | built, not released | commits `7a01350` to `efd8178`, ADR-019 |
| C. Test on whole papers in the real app | done | phase 0 |
| D. Is the model suitable? | new | phase 1 |
| D2. A connected service: *Everything* or *Custom*, and a limit for a paper | new | phase 1b |
| D3. A model server on another computer at home | built, not released | phase 1c, `docs/design/home-server.md`, ADR-021 |
| D4. Equations are found whole | built, not released | phase 1d, `docs/design/home-server.md` |
| E. Connections and summaries with proven formulas only | new | phases 2 and 5 |
| F. *Enhance* in Contents, on an equation and in the AI outline | new | phase 3 |
| G. The message after copying LaTeX | new | phase 4 |

## 2. Words

- **Proven**: the rule of ADR-019 says *Sure*. The word of a model is never a proof.
- **Enhance**: a picture model corrects a reading that is not proven, in small edits; the rule judges the result.
- **Suitable model**: the model chosen for *Equations* on the page *AI model* that passed the check of
  phase 1. It may be on a service or on this computer.

| | Proven at once | Not proven, suitable model | Not proven, no suitable model |
|---|---|---|---|
| Reading and copying | *Sure* | *Compare*; *Enhance* is offered | *Compare*; says why there is no *Enhance* |
| Summary, explanation, notes | used | enhanced ones used if proven, else as "not proven" | said to be not proven, with its page |
| Connections | used | enhanced by itself, then used; said to be *read by a model, not proven* | left out |
| Connections, edited by the person | used | used; said to be *edited by you, not proven* | the same |
| Connections, confirmed by the person | used | used; said to be *confirmed by you* | the same |

## 3. Phases

Each phase ends with its tests green, a commit and a push. The numbers marked *start value* are guesses: they are
settled with the results of phase 0 and then written here.

### Phase 0. A sound base

- Finish the test on five whole papers (`spikes/s8-equation-loop/RESULTS.md`), with every equation the app finds.
- Bring its commits and `main` into this branch.
- **Done when** the report gives, for each paper: how many equations are proven, how many of these are wrong, how
  many need *Enhance*, and the tokens and time. **A wrong one among the proven stops the plan** until the rule
  is mended and the saved sets are run again.

**Done on 2026-12-27.** Seven papers: five, and two more because the app found no equation in two of them.

| | Measured |
|---|---|
| Equations found, and tested | 184, 103 |
| Boxes that hold one whole equation | 60 of 103 |
| Proven without a model | 3, all right |
| Sent to the model | 100 |
| Proven after the model | 1 more, right |
| Whole equations read right | 19 before, 27 after |
| Tokens for one equation that is sent | 11,200 on average; 3,500 to 12,800 by paper |
| Time of the model for one equation | median 18 s, slowest 105 s |

No wrong one is among the proven, so the rule stays as it is. Two results change the plan:

- **Proven is rare in real papers**: 4 of 103. Connections will use few formulas, and *Enhance* adds few to them: one
  newly proven equation for 100 that were sent.
- **The cost is higher** than the 5,300 to 8,700 tokens measured on made-up equations.

### Phase 1. Is the model suitable?

- A short check with 4 made-up equations (*start value*) that ship with the app, as pictures with a first reading
  that holds a known mistake. They hold nothing of the person's papers.
- **Suitable**: at least 3 of 4 are right, none that was right is spoiled, and the median is under 30 seconds for
  an equation (*start values*).
- It runs once, when a model is chosen for equations, after a line that says it takes a few requests; again only
  when the model, the service or the version of the check changes, or on *Check again*.
- The result has three values besides *suitable*: **no model**, **makes mistakes**, **too slow**. A network fault,
  a refused key or no credit is **not** a verdict: nothing is kept and the app says what happened.
- *Settings → AI model → Equations* shows the result in one line. A model that failed can still be used by hand, with
  a warning; it is never used by itself.
- **Done when** the test server plays a good, a wrong, a slow and a broken model and each gets its own result.

**Done on 2026-12-27.** The start values stay. A good model takes 8 requests (two for each equation), a wrong one ends
as *makes mistakes* with 1 of 4, and a refused key keeps the last result (`e2e/service.mjs`).

**With a real model (2026-12-27).** The picture model of phase 0 was tried 15 times. Each time it had 3 of 4 right in
a median of 5 to 12 seconds, and each time it spoiled the one that was right already: it moved a letter under a root
that does not cover it. The picture is clear, so the mistake is the model's. The verdict is *makes mistakes*: this
model works by hand and is **not used by itself** in connections. The check was not changed after this result. One
right equation says little about how often a model spoils one (6 of 111 in the earlier tests), so whether a longer
check should allow a rare mistake is a question for the owner. Every result is still judged by the rule.

**By hand, after phase 1d (2026-12-28).** An earlier trial on two papers was made without the page model and before the
boxes were mended, so it does not count any more. It was done again with the 58 numbered equations of the made-up set 2
(57 were read):

| | Before | After |
|---|---|---|
| *Sure* without a model | 44 | |
| sent to the model | 13 | |
| of these right | 7 | 13 |
| of these *Sure* | 0 | 3 |
| *Sure* and wrong | 0 | 0 |

It mended all 6 wrong ones and spoiled none of the 7 right ones; 4 to 40 seconds and about 8,900 tokens each (16,500 in
the most expensive document). 13 equations are few, and made-up ones are easier than those of published papers.

**How many are enhanced by themselves: 3 stays.** Three take 27,000 to 50,000 tokens, which leaves half of the *Normal*
limit for reading and questions; five could take over 80,000. The estimate of 11,200 for each stays too.

### Phase 1b. Connecting a service: everything, or custom

Today *Connect a service* has *Use it for: Everything / Only some work*, but *Everything* leaves equations out, the
kinds of work are not explained, and nothing counts tokens.

**Everything (the default)**

- One press on *Connect* and the service does all work, equations too. Because this sends pictures, the same step
  says so in one line: *Pictures of equations are sent too.* This changes ADR-019, point 7 ("no default"); ADR-020
  records it.
- Services that are connected already keep the choices the person made. Equations are **not** switched on for them.
- A paper that is kept offline is never sent, and *Air-gapped* wins over everything, as today.

**Custom**

- One row for each kind of work: its name, a switch, one plain line that says what it does, its model, and how much
  it uses (*little*, *medium*, *much*). The three words come from measured runs, not from a guess.
- The kinds are those of `ROUTED` in `ui/reader/src/shell/where-models.ts`, so a new kind cannot be forgotten: a test
  fails when one has no name, line or measure.
- What is switched off runs on this computer. When nothing there can do it, the row says that this work is off.
- The page *AI model* takes the names and lines from the same place (`Work.tsx`).

**A limit for each paper**

- *Low*, *Normal* and *No limit*; in Custom also a number. *Normal* is the default: 100,000 tokens, *Low* 30,000
  (*start values*, settled with the use measured in phase 0).
- The app counts what each paper used, by the numbers the service returns. A service that returns none is estimated,
  and the number says *about*. The paper shows *42k of 100k tokens used*.
- At the limit, work that **runs by itself** stops (connections, Enhance behind them), and says so. Work the person
  **asked for** is never cut in the middle: before the next request the app asks *This paper reached its limit. Go on?*
- Models on this computer are not counted. Work over several papers is shared among the papers it read.

What one paper takes, measured with a stand-in on three papers of the test set (letters sent, divided by 4; answers
come on top):

| Work | Requests | Tokens | Word |
|---|---|---|---|
| Understanding a paper | 12 to 27 | 12,300 to 29,200 | much |
| Reading: AI outline, Quick read, one matrix column, methods | 12 | 18,100 to 21,000 | much |
| Checking one equation (phase 0, real model) | 3 or more | 11,200 | much |
| One chat question | 1 | 1,700, and more in a long chat | medium |
| Citation links, folders for three papers | 0 to 1 | up to 540 | little |
| Explaining a sentence, continuing a note | 1 | 180 to 350 | little |

So the limits stay: *Normal* holds all reading of a paper (30,000 to 50,000), 3 equations and a chat; *Low* holds the
understanding of a paper alone.

- **Done when** tests show: a new service does every kind; an older one keeps its routes; the count is right with
  and without numbers from the service; at the limit own work stops and a question asks; and the page is right in a
  narrow window and in both themes.

**Done on 2026-12-27.** One component shows the rows in the setup and in Settings, and a test fails when a kind of work
has no name, line or measure. Checked with a stand-in service in the real app (`e2e/service.mjs`, `e2e/connect.mjs`).

### The main AI page

Founder, 2026-12-29. It takes the place of *Where models run* and of *Custom* in Settings.

1. Three cards: **API** (services elsewhere), **Local** (this computer and servers at home), **Hybrid** (all). Each mode
   keeps its own choices.
2. In *Local* only: *Use one model for all*, because changing between models takes time. It is not there when one model
   does all work already. Equations go along only when that model may do them; a switched-off task stays off.
3. **Your models** are cards: in *Hybrid* two columns, *Online* and *Local*; else two of the same kind; one when the
   window is narrow. A card has the sign of the place, the name, where it runs with what is known of it, the dot of its
   state, its tick for Chat and a pencil. No brand signs and no prices.
4. **Add a model** stands above the cards and opens the three ways of connecting. *This computer* also has *Download a
   model*.
5. **One model for each other task**: eight tiles, each with a list of this mode's models and *Off*.
6. **More settings**, closed: the limit of a paper, the models and folders on this computer and their order, the
   graphics card, servers, and a server by hand.

- The chat takes several models. Its menu shows the ticked ones and nothing else, in the order of the cards. New chats
  begin with the one chosen last, kept for each mode; when it is gone, with the first ticked one. An open chat keeps its
  own; when that one is gone, it moves on and one line says so. The engine refuses any other model as well.
- **State.** Working, key not accepted, not answering, no credit, limit reached, not tested yet: from the last test or the
  last real answer (`connect.ts`, `whyNot`). A fault of the key or the credit counts for every model of the service.
  Nothing is tested by opening the page. When a limit ends is said only when the service said so.
- **A fault is a "!"**, never a long text or a tinted card. Its explanation comes on hover, focus and press and is read
  aloud; pressing it opens the panel with what helps. The same mark is on the tasks and in the chat.
- **The panel behind the pencil** changes name, key and address. A kept key is never shown and never sent to a new
  address. The old key stays until the new one passed the test. Removing asks once and names the work that loses its
  model.
- **The setup** uses the same parts: the modes, then the ways to a model; in *Hybrid* first an online one, then one of
  your own. *Not now* is always there, and nothing is downloaded before the button is pressed.
- Every kind of work has its own tile, so none had to be grouped and no choice had to be overwritten.
- A model that does not answer is never replaced by another one.
- The order under *More settings* counts only where no model was chosen.
- A newly connected model does not wait in another mode: when it does not belong to the current one, connecting it
  changes the mode, and the choices of the mode before stay.

### Phases 1c and 1d. A server at home, and whole equations

Added by the founder while phases 2 to 5 were built. Their short form is `docs/design/home-server.md`; 0.3.1 is not
ready without them. **Both are built (2026-12-28)**; what was measured is in `spikes/s9-equation-boxes/RESULTS.md`.
After 1d, connections and *Enhance* are measured again, because the boxes of equations change.

### Phase 2. Connections use proven formulas only

This comes before the buttons, because today a wrong formula can join two papers without anyone seeing it:
`engines/connections/facade/src/gather.rs` takes every LaTeX and does not look at `check`.

**Step 2a, without a model**

- `gather.rs` keeps a formula only when `check` is *Sure*.
- Lines of plain PDF text that look like an equation (`EquationFrom::Text`) are left out too: their levels and
  fractions are lost, so they are not proven. Equations the paper **names** in a sentence stay, because these are
  words and not a reading.
- `PROFILE_VERSION` goes up, so old maps do not keep unproven formulas. The map is made again in the background.
- The map says in one line what it did: *Equations: 14 proven ones are used, 23 are left out.*
- Before and after are compared on the same papers: links gained, links lost, and each lost link looked at.

**Measured after phase 1d (2026-12-28)** on 24 papers of the test set, against the app before this phase: 58 links
before, 59 after; **none lost, one gained**, and that one is right (two papers with Poisson's equation). One link
changed its kind. The map uses 59 equations and leaves 325 out. Three long papers (NACA 1135, 2511.21915, 2601.05155)
were left out of this run, because reading all their equations takes hours. So few links hang on a formula because
most equations are found by their name in a sentence. Contents and connections know only equations with a printed
number, as before; one without a number can be read on the page.

**Step 2b, with a suitable model**

- The map is built first without waiting. Enhancing runs behind it, and links by formula are added when it ends.
- **Asked once, before the first picture is sent.** One card says how many equations, about how many tokens, where
  the pictures go, and the limit of each paper. *Not now* builds the map without them. After a yes it goes on by
  itself, also for papers added later, until the limit; it can be switched off at any time.
- The limit is that of the paper (phase 1b); there is no second one. At most 3 equations of a paper are enhanced by
  themselves, so that this work does not use up the limit. Measured cost: 9,000 to 16,500 tokens for an equation
  that is sent (above, *By hand*); the app counts with 11,200. (The start value was 5; that would take more than half of the *Normal* limit.)
- The main equations go first: numbered ones, then those the text refers to most often.
- A paper that is kept offline is never sent. An equation a model has looked at is not sent again.
- What is still not proven after *Enhance* was left out at first. Since 2026-12-28 it is used (below).
- This changes ADR-019, point 7 ("never in the background"). A new **ADR-020** records it: only for connections,
  only with a model good enough for it, only after that one yes, only up to the limit.
- **Done when** tests show: no model gives no unproven formula in any profile; a model that answers wrong adds
  none; the limit holds; *offline* papers send nothing; a stop in the middle leaves a whole map.

**Done on 2026-12-27**, with a stand-in model (`e2e/enhance.mjs`). A paper with 25 equations has 8 proven and 17 left
out; the card names 3 equations and about 33,600 tokens, and nothing is sent before the yes. The real model of phase 1
did not pass its check, so this work was **not** seen running by itself with a real model.

**Changed by the founder on 2026-12-28: every enhanced equation is used.** Most equations with the exclamation mark
have only a small fault that does not touch what they say.

- **Used**: *Sure* ones, and those a model has looked at, whether it changed the LaTeX or agreed, also when the person
  pressed *Enhance*. Of *Before* and *After* the one in use counts.
- **Used too: what the person edited**, with or without a model. They compared it with the page. This holds also for a
  box that may not hold one whole equation, because they wrote the whole formula. A link says *edited by you, not
  proven*, and the map counts these apart. Saving, changing or taking back an edit renews the profile of the paper.
- **Used too: what the person confirmed** with the tick in the card, for the LaTeX that was on screen and no other. A
  link says *confirmed by you*. Taking the tick off takes it back to what it was before.
- **Not used**: any other reading of the app that is not proven, a model's or a confirmed reading of a box that may not hold one whole
  equation, and LaTeX that cannot be drawn.
- **Enhanced is not *Sure*.** The mark stays. A link that rests on such a formula says *read by a model, not proven*
  beside the equation and its sentence, and the map counts proven, read by a model, edited, confirmed and left out apart.
- **A second verdict of the same trial**: *good enough for connections* when all 4 made-up equations say at the end
  what is printed. Faults of style (upright or bold, a line under a letter, a stop at the end) and slowness do not
  count; a sign, an operator, an index, an exponent or what stands under a root does. *Suitable* stays as strict as it
  was, for the whole list and for the message after copying. Settings say both in plain words.
- **Links compare meaning**: how a formula is set neither makes nor breaks a match. Before, a bold letter was another
  letter, and `\sqrt{u}^2` was read as `\sqrt{u^2}`.

**Measured on 2026-12-28** (24 papers of the test set, 384 numbered equations, 344 read, 59 *Sure*):

| | Formulas used | Links | of these with an equation |
|---|---|---|---|
| before | 59 | 59 | 17 |
| with 8 results a model had already given | 67 | 59 | 17 |
| with the first three open ones of each paper | 110 | 59 | 17 |
| with every open one | 321 | 59 | 17 |

No link is new, lost or changed, so none is wrong. The last two rows use the app's own reading in the place of a model's
answer. There are two reasons. Only 23 of the readings have a form that links can compare: systems, sums and integrals
have none. And an equation that a paper gives only once is not taken as its own problem (design of connections, §16.7),
so by itself it joins nothing. Trying it without the second rule changed nothing either on these papers.

**Wrong on purpose.** In 16 well-known equations every sign was flipped, and every exponent and index was lost or
changed, one at a time: 93 readings. 80 of them have a form, and each was compared with the 15 other equations. As if
every paper called its equation its own, which is the worst case, 18 of 1,200 pairs were joined wrongly, all by an
index of a derivative (`u_{xx}` read as `u`), 184 lost a true link. A flipped sign or a changed exponent made none. In
the 24 papers the same faults, 135 in all, made no new link and lost one.

**One real picture model** was given the made-up equations 18 times. Each time it kept 3 of 4 and moved a letter under a
root that does not cover it. That changes the meaning, so it is good enough for neither verdict, and the app enhances
nothing by itself with it.

### Phase 3. The Enhance button

- **Contents → Equations.** Above the list: *18 of 30 proven* and **Enhance 12**. Each picture has a small mark,
  *Sure* or *Compare*, and one that is not proven has its own **Enhance**.
- What was never read is read first, on this computer and free. Only then the app says how many are left and about
  how many tokens they take, and asks as today, once for a paper.
- It runs in the background with *8 of 12* and **Stop**. What is done stays done. Closing the paper does not lose it.
- A small line in **AI outline** leads to the same button. There is one button and one piece of code, not two.
- Without a suitable model the button gives way to one line with the reason, and **Connect a model**.
- **What the model changed is shown.** When the result is not proven, the card shows *Before* and *After* beside the
  picture and the person picks. The first reading is always kept: the model spoiled 6 right readings of 111 in the
  test.
- **Done when** an end-to-end run covers: enhance one, enhance all, stop, start again, no model, offline paper; in a
  narrow side panel too.

**Changed on 2026-12-28 (founder).** The button reads **Enhance all (12)** and is there for a model that makes mistakes
or is too slow as well, with a warning beside it and *Choose another*. It works on a press only, after the same
question; connections never start such a model. *Not proven* in the card says why.

**Likely right, added on 2026-12-29 (founder).** A mark between *Not proven* and *Sure* for an equation a model has
looked at: ADR-019, point 14, says how it is earned. A press asks a comparison of about 2,400 tokens and sometimes a
second look; the question before the start counts 15,700 for an equation and 4,500 for one a model has looked at
already. The automatic work behind the connections asks none of this and keeps its 11,200.

**Done on 2026-12-27** with a stand-in model (`e2e/enhance-paper.mjs`). The offline paper is covered by a test of the
engine and not end to end, because the stand-in runs on this computer.

### Phase 4. Copying LaTeX

Copying is never held up. The LaTeX is copied at once, and a small message follows; no dialog opens.

| State | Message | Button |
|---|---|---|
| Proven | *LaTeX copied* | none |
| Not proven, suitable model | *LaTeX copied, but it is not proven.* | **Enhance** |
| Not proven, no model | *LaTeX copied. LaTeX-OCR read it on this computer and it may hold a mistake: compare it with the page.* | **Connect a model** |
| Not proven, model not suitable | the same, and *The chosen model is not reliable* (or *fast*) *enough for this.* | **Choose another** |
| A model has looked, still not proven | *LaTeX copied. {model} checked it, but it is not proven: compare it with the page.* | none |

- After **Enhance** the clipboard is **not** changed behind the person's back, since it may hold something else by
  then. A message says *The better LaTeX is ready* with **Copy**.
- The first picture of a paper still needs the yes of ADR-019, in the same place.
- The same messages come from the menu on the page and from the equation's card: one function for both.
- **Done when** each row has a test, and one shows that the clipboard stays as it was.

**Done on 2026-12-27** (`e2e/enhance-paper.mjs` and the tests of the window).

### Phase 5. Summaries, explanations and notes

- `engines/understanding` gives the model a formula as LaTeX only with its state. An unproven one is marked *not
  proven, may be misread*, and the text of the PDF goes beside it.
- An answer that rests on an unproven equation shows *Equation (7), p. 4: compare with the page* as a link. The
  check of units says nothing about an unproven formula, instead of giving a verdict on a misreading.
- An equation that was enhanced is used by itself. A summary never sends pictures on its own.
- **Done when** a planted wrong reading does not come back as a plain statement in the explanation, the notes or the
  AI outline.

What the code showed: the AI outline, summaries and the chat read the **text** of a paper and never its LaTeX, so no
misreading can reach them and nothing had to change there. Only the explanation of an equation and *Continue* in the
notes use LaTeX. For these, three rules by code stand beside the words to the model:
- a sentence with a number that stands only in the unproven LaTeX is left out;
- a symbol the paper does not explain is not listed, since it may be one that was misread;
- a suggestion for the notes names the unproven equations it may rest on, and keeps the link to the page when it is
  taken over.

**Done on 2026-12-27.** Three tests plant a wrong reading: in an explanation, in the name of an equation and in a
suggestion for the notes.

### Phase 6. Ready for the founder

- `cargo xtask check`, every end-to-end suite, and CI on Windows, macOS and Linux.
- The whole way by hand in the real app on a copy of the data, with a real model, on papers no test has used.
- Version 0.3.1, `CHANGELOG.md`, `docs/releases/v0.3.1-alpha.md`, the README and `docs/guides/set-up-ai.md`.
- **Stop.** The founder decides about `main`, and separately about the release.

**What came out (2026-12-28).**

- The four hand-labelled papers (`cargo xtask eval intel`, with the page model), F1: references 100, citation markers
  97.6, mentions 97.4, boxes 87.9. On 2026-12-13 they were 99.8, 97.1, 100 and 88.9. What is lost is one table (Table 1
  of the GCB paper) and its two mentions. A build of the state before this plan misses it too, so it is not a fault of
  0.3.1; it is left for a later version.
- Suites on Windows, on the founder's laptop: all pass but two checks of `reader`, which pass on the CI machines, and
  three of `intel` (the AI outline, its quotes, translating a selection). These three need a language model, and the
  computer had no memory left for one, so they were not run. `update` needs an installer and `memory` a language model;
  they were not run either.
- Three faults were in the tests, not in the app, and are mended: the stand-in for a picture model did not find the LaTeX
  in a question that also counts signs; a paper just added was clicked in the library before it was there; a figure's
  card was opened while the page still moved.
- Added at the end: the first start takes the keys that older versions wrote into the event log out of it. The log is
  written again beside the old one with a new chain, checked to its end, and only then put in its place; damaged logs
  kept aside are done too. When another program has the library open, the app starts as usual, says so and tries again at
  the next start. The link of *Other* (*Another service* then) shows the example `https://api.example.com/v1`.
- After the first trial by the founder: *Compare* looked like a button and did nothing. It now goes to the equation and
  opens a card with the page and the drawn reading. The marks that cannot be pressed are plain text, also in the card
  and in *Custom* of *Connect a service*. A look by the person proves nothing: *Sure* is unchanged.
- Then the tick (founder, 2026-12-28): the person confirms in the card that both are the same. Green is the word of the
  person, blue the proof of the app (`document.confirm_equation`, ADR-019, point 9).
- Then, from the same trial: signs beside the number in place of words; the same menu for an equation in the list and on
  the page; LaTeX corrected by hand (`document.edit_equation`, ADR-019); a service connected before 0.3.1 is offered for
  equations in place of *Connect AI*, and *switched off* is told apart from *never chosen*; a model that did not pass its
  trial can be used for one equation by hand.

## 4. Order

`0 → 1 → 1b → 1c → 1d → 2a → 2b → 3 → 4 → 5 → 6`. 1c and 1d came later and are built after 5 and before 6. Step 2a
needs no model and can start before phase 1. Phases 3 and 4 share the
state of phase 1 and the text of one message function, so they are not built side by side.

## 5. What can go wrong

| Risk | What is done |
|---|---|
| Few formulas are proven, so few links come from formulas | That is the choice made: none rather than wrong. The map says how many were left out |
| Tokens are spent without notice | One question before, one limit for a paper, the main equations first, each equation once |
| A model passes the short check and is still weak | Its result is judged by the rule and is never called *Sure*. In the connections it can make a wrong link; the link says that it rests on a formula that is not proven |
| The map takes longer | It is shown first; formulas come after it |
| Messages after copying become a nuisance | They leave by themselves and never ask for an answer |
| KaTeX is in the app now, for the check only | Recorded in ADR-019; the founder confirms it before `main` |

## 6. Not in 0.3.1

- `https` with a certificate made at home, and a search of the network for servers.
- Editing PDFs, new embedding models and changes to chat search.
- Enhancing a whole library with one press.
- *Sure* for scanned pages: the rule needs the characters of the PDF.
