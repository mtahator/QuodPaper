# Plan for 0.3.2: wrong and misleading answers

A user of the app listed 24 problems. This file says for each one why it happened, what changes, which
test holds it, and how far it is. A cause is **confirmed** only when a failing test or a
reproduction showed it; before that it is *read from the code*.

Rules for all of them: the general rule before a longer word list; a guess is never shown as a fact;
nothing a person made is lost; the AI service is not asked again for what is still right.

| # | Problem | Cause | Fix | Test | State |
|---|---|---|---|---|---|
| 1 | An abbreviation got a wrong meaning | A meaning is guessed from words every field uses, and the list cannot know that the right one is missing | Everyday words support a meaning, a word of its own must tell it; one-word definitions are read | `ep-text` `everyday_words_do_not_choose_a_meaning`, `one_word_can_hold_all_the_letters` | confirmed, fixed |
| 2 | "Same method, other names" from that guess | A guessed meaning counted like one the paper gives | A guess names no method and makes no link | `connections/facade` `a_paper_read_anew_makes_a_new_map` | confirmed, fixed |
| 3 | A list or a loose phrase taken as the meaning | The letters could stand anywhere inside the words, across commas | Every word that counts gives a letter; a list only by its first letters | `ep-text` `a_list_and_words_that_only_hold_the_letters_define_nothing` | confirmed, fixed |
| 4, 13 | A link stayed, even "Strong", though its explanation denied it | The model was told to refuse only when the quotes are about different things, and a refusal dropped the sentence, not the reason | The model judges the kind of link; see *Refused reasons* | `connections/core` `a_doubted_reason_is_weak_and_one_refused_twice_is_gone`, `an_equation_the_app_proved_is_doubted_never_taken_away`; `connections/facade` `a_reason_the_model_refuses_twice_leaves_the_link_and_stays_away` | confirmed, fixed; a link that lost its last reason leaves the map without a trace a person can see |
| 5, 12 | Papers joined by general words | Names found by their shape pass with any words before the head | See *General words* | `connections/core` `a_section_many_papers_have_joins_none_of_them`, `a_known_method_joins_papers_though_its_name_begins_with_a_plain_word` | confirmed, fixed |
| 6 | Author roles shared | Back matter was read as text of the paper | See *General words* | `ep-text` tests of `statements`; `connections/core` `profile` tests | confirmed, fixed |
| 7 | "Not stated" though the paper says it | The model saw only the 12 passages the search put first; nothing said that others hold the name | See *Answers of the table* | `knowledge/facade` `matrix`: `what_the_paper_names_once_is_shown_to_the_model`, `not_stated_is_said_only_of_what_the_paper_does_not_name` | confirmed, fixed |
| 8 | A quote did not prove its answer | It was only checked to stand in the passage | It names what was asked, or a second quote does | `a_quote_that_does_not_name_the_thing_is_no_proof_alone` | confirmed, fixed |
| 9 | A vague answer about a method | As 8 | As 8: "only mentioned" is shown with the sentence that mentions it | as 8 | confirmed, fixed |
| 10 | Wrong meanings of symbols | A meaning said anywhere in the pages read won over one named beside the equation; formulas ("min(x, 1 − x)") and properties ("is continuous") were taken for meanings; a list of names shifted by one; the letter of "(8b)" was a symbol | See *Meanings of symbols* | `understanding/core` `symbols` | confirmed on public papers, fixed for these causes |
| 11 | Symbols shown as raw text | The model is asked for plain text ("h_i"), and the card showed it and the plain names as they are | The card draws them, in the table, the text and the units; the plain text stays when one cannot be drawn | `symbols.test.mjs` | confirmed, fixed |
| 14 | "0 already in your library" | Works were marked when the walk was made, and the walk is kept | Marked each time it is shown, also by the DOI printed in the file; an open walk follows the library | `connections/facade` `a_kept_walk_knows_the_library_of_now` | confirmed, fixed |
| 15 | A critique was missing | Only the most cited works citing the paper were asked for, and then only the most alike kept | Comments, replies, corrections and retractions are asked for and always kept | `knowledge/adapters/scholar` `notices`; `connections/facade` `a_critique_is_always_kept` | confirmed, fixed |
| 16 | Open papers were not downloaded | Many publishers refuse programs, no copy of PubMed Central was asked for, and one vague reason was given for everything | The open data store of PubMed Central, the DOI in a refused address, a reason for every site; see *Free copies* | `ep-text` `pmc`, `ep-knowledge` `references`, `from-web.test.mjs` | confirmed, fixed; some papers stay closed to programs |
| 17 | Two long papers slow in the table | The app itself needs 0.1–0.6 s for a cell; the rest is the model reading | Nothing to repair in the app; a cell now reads further only while there is no proven answer | measured, see *Answers of the table* | measured; a fast service was not tried |
| 18 | Numbers with a remark skipped | A cell such as "355,000 (broken)" was no number | Fixed in 0.3.1 | `understanding/core` `a_remark_beside_a_number_does_not_hide_it` | shown as already fixed |
| 19 | "100" found "1000" | A search word was looked for anywhere within a word, digits too | The end of a search word that is a digit may not touch another digit | `ep-workspace` `a_number_is_found_as_a_whole_number` | confirmed, fixed |
| 20 | Dragging over an equation | Over an empty place the browser takes a word from anywhere on the page, and an equation is mostly empty places | The ends of a drag are the letters printed nearest to it (`viewer/caret.ts`) | `caret.test.mjs` (`an empty place in an equation of one column is not in the other column`), e2e `a_drag_over_an_equation_stays_in_it` | confirmed, fixed: of 10,296 places in 132 equations, 6,691 led out of the equation before and 339 then. The check in the app still found a jump to the other column of a page; a short piece now knows how wide its column is. On all 27 papers, 98 pages, 56,133 places: 1,217 led out without this, 366 with it |
| 21 | Damaged text in quotes | A shape such as "ffi" that the font does not name was taken for a soft hyphen and dropped; hyphens of line ends and captions stayed within sentences | See *Damaged text* | `document/core` `ligatures`, `knowledge/core` `hyphens` and `blocks`, `ep-knowledge` `letters_printed_as_one_shape_are_read_and_found` | confirmed, fixed; a font that gives a wrong letter for the shape is not |
| 22 | One topic for a large library | Papers were joined one after the other, so words and references all of them share made a chain | See *Groups of the map* | `connections/core` `groups` tests | confirmed, fixed |
| 23 | 8 minutes to prepare | For each equation a picture of its page was drawn that nobody looks at | The equations of a paper are read in one question, without pictures | `ep-document` `equations_are_read_together_and_no_picture_is_made` | confirmed, fixed in part; see *Time to prepare* |
| 24 | The AI service was used unasked | Papers were read by a service as soon as one was connected; the limit is per paper, so nothing looked at the sum | A question with the total before more than one paper's limit is used by itself: start, later or never; see *Before many papers are read* | `ep-knowledge` `a_service_reads_many_papers_only_after_a_yes`, `ep-connections` `links_are_explained_ahead_by_a_server_only_and_once` | done |

## Refused reasons

A link stands on reasons: a method, an equation, shared references. The model that explains a link now
says two things apart: what the quotes say, and whether they show this *kind* of link.

- One "no" makes the reason **doubted**: the link stays and is shown as weak, never as strong.
- The question is then asked once more in other words. Two times "no" and the reason is **set aside**:
  the link keeps its other reasons with their own kind and strength, or leaves the map.
- An equation the app itself proved on both sides is only ever doubted: a proof stands above a model.
  Shared references are counted, not judged.
- The verdict belongs to the quotes it was given for. It is kept when the links are made again, and it
  no longer holds when a quote changes. Asking for the explanation again also asks for the verdict.
- What was set aside is told with the link, with the model's sentence.

## General words

- Author contributions, funding, data availability, conflicts of interest, ethics and the like are
  not the text of the paper, with a heading or without one.
- A name found only by its shape must be one: general words before a general head are none.
- A name that many papers give one of their sections joins none of them, unless it is a known method.
- A known method counts though its name begins with a plain word ("large eddy simulation").

## Answers of the table

- The names in a question (exact words, abbreviations and what they stand for) are looked up in the
  whole paper. Passages that hold them are read in turn with the best of the search, in up to three
  looks, until an answer is proven.
- An answer is proven when its quote stands in the paper and names what was asked, or a second quote,
  the same sentence or the one beside it, does.
- Three things are told apart: a proven answer; **not proven** (something may be there: a value
  without a proof, or only the place where the thing is named); **not stated** (the paper was read
  and does not name it).
- Measured on 27 public papers: of 155 names that stand in one or two passages, the best 12 passages
  held 118; now all 155 are in the first look.

## Groups of the map

Papers are grouped by the meaning of their abstracts (without an embedding model: title and opening),
with the links as a second voice.

- What all vectors of a library share is taken out first, so a library on one subject still falls
  into parts. References most papers cite count little.
- One tree is built from all papers; groups are cut from it. A paper that fits nowhere stays outside.
- Neighbour graphs with communities were tried on the same made-up libraries. The tree was as good or
  better on clear sets (200 papers: 0.99 against 0.91; 22 papers of six topics: 1.00 against 0.78),
  and leaves fewer papers out; on very vague sets the graph was better (0.89 against 0.80).
- Before and after, agreement with the true parts (adjusted Rand): 200 papers in 8 parts 0.00 → 1.00,
  105 in 4 parts 0.00 → 1.00, 56 in 5 parts 0.00 → 1.00, 22 in 6 topics 1.00 → 1.00.
  All of these are made-up sets; a real library with a real embedding model was not measured.
- Names come from the words that set a group apart from its neighbours.

## Levels of the map

Broad, Medium and Detailed are three cuts of the one tree, so each group lies inside one of the level
above. The number of groups comes from the papers. A level that shows nothing new is left out, and a
small library has no control. Papers keep their places; only clouds and names change.

## Names by a model

A group has a simple name without a model. When a service is connected and the map is opened, it is
asked for a better name and one line about the group: from the start of the three papers nearest the
centre and the names of the groups beside it. The model never decides which papers belong together.
A name is kept only when its words stand in the papers of the group. It is kept while the group has
the same papers, so a new paper costs only the groups it changes. As with links, a model on this
computer is not asked by itself. Papers kept offline are not sent, nor names that come from them.

About 1,000 tokens a group: 7 groups for the 27 public papers, 32 for a made-up library of 200, so
200 to 300 tokens for each paper. This is part of the number shown before a large library is read.
How good the names are was not measured: that needs a real model.

## Comments and corrections

Discover asks for the works citing the paper whose titles say they are a comment, a reply, a
correction or a retraction, and for what the publisher registered. A title must name the paper or one
of its authors. When the authors themselves reply to a work that also cites the paper, that work is a
critique, whatever its title. A critique that says nothing of this in its title and has no reply is
not known for one.

## Time to prepare

Measured on 27 public papers with a release build, without a language model, an embedding model or
the formula model: 115 s before, 65 s after (4.3 s and 2.4 s a paper). What is left is reading the
pages, about 30 to 50 ms each. A second look at the same papers takes 2 s. Opening a kept map of 200
made-up papers takes under a second.

Not measured: the time the models take. With them a paper takes longer, and how much depends on the
computer or the service.

## Damaged text

Letters printed as one shape (ff, fi, fl, ffi, ffl) that the font does not name are written out only
when exactly one of the five makes a known word, and the same shape does so in more than half of its
places on the page. Everything else stays marked as unknown. A word broken at the end of a line is
joined, or keeps its hyphen, as the paper writes it elsewhere. A caption within a sentence becomes a
passage part of its own, and the sentence goes on. All this is done where the text of a page and its
passages are made, so quotes, search and answers see the same words, and a quote is still found at
its place on the page.

Measured on the 27 public papers (2,938 passages): soft hyphens 2,483 before, 0 after; broken words
16 before, 0 after; captions within running text 48 before, 32 after. Nearly all of those 32 are
words of the drawing itself before its caption, not sentences; such words now go
with the caption, when a sentence ends before them. Of about 2,100 words joined, about one
in a hundred loses a hyphen it should have, where the paper writes the word nowhere else.

Not repaired: a font that names the shape with a wrong letter ("effcient" for "efficient"); nothing in
the file tells that a letter is missing.

## Meanings of symbols

A meaning is looked for on the page of the equation, its neighbours and the lists of symbols. Beside
the equation (600 characters) one that is said ("u is the velocity") comes first, then one that is
only named ("the velocity u"), then one farther away. What stands more than 1,500 characters after
the equation is about another one, unless it is in a list of symbols. A meaning is made of words: it
ends where a formula begins, and a property alone is none. What a model finds is kept only when its
sentence does not say it of another symbol. No meaning is better than a wrong one: the card says
"not explained in the paper".

Looked at by eye on the 27 public papers, for 192 lines that look like numbered equations: 114
symbols had a meaning before, 76 have one now. Almost all of the others were formulas, properties,
or were said of something else; a few right ones are lost because they stand too far after the
equation. Still wrong at times: papers read from a bad scan, and one letter used for two things
within a page.

## Free copies

Asked on 2026-12-29 for 16 open papers of 15 publishers: 7 publishers' sites refused programs or
were out of order. Neither the kind of file asked for nor kept cookies made a difference. The websites
of PubMed Central and Europe PMC refuse programs too, but PubMed Central keeps an open data store for
them, which had 9 of 11 papers looked for there. The app does not get round a refusal: it asks the
next free place, and says for each site what came of it.

The order is: the copy the sources name first, PubMed Central, then other archives. A paper whose
number at PubMed Central is known can be added even when no source gives an address of a PDF. When a
publisher's address is refused and holds a DOI, free copies of that DOI are looked for, if the sources
may be asked. The reasons are: refused, nothing there, no answer, a page without a PDF.

## Not in this version

Grouping by other angles (method, material, time).

## A card for each paper

A link "same method" came up when both papers only had the name in them. Now it needs both to use the
method. The sentences around a name tell whether the paper uses it, only names it, or leave it open.
Only named: no link. Left open: a weaker reason that says "not certain that both papers use it".

The card is not a second reading. The digest already keeps, with quotes and pages, what the problem
is (introduction), what was studied (abstract) and what came out (results). The methods, used or only
named, are now asked in the same request, in at most six sections. The separate question
about a paper's own methods is gone. Digests made before are not read again: for them the words of the
paper count, and the answers kept from the old question.

Measured on the 27 public papers without a model: 52 links before, 47 after. Of 45 reasons "method"
before, about 8 rested on something wrong (a plain word such as "expansion", a table of comparison, a
method only named); these are gone, or the link stays for its true reason. No link that is clearly
right was lost; one pair of theses that both name the same statistical methods was, and it may have
been right. The words were chosen while looking at these papers, so papers not used here are looked
at separately. The part of the model could not be measured: a recorded model does not read. It adds
about 1,400 tokens to a paper; the question it replaces took about 2,500.

No rule makes a link "same problem" today, so there was none to make more careful.

## Before many papers are read

Every quick digest, made without a model, says about how many tokens reading its paper takes. When a
service would read papers by itself that take more together than one paper may use, none is begun and
the person is asked: start, later, or never by itself. Links explained ahead for the map ask the same
way. A paper that is opened is read at once, and a model on this computer needs no question.

Measured with a recorded model on the 27 public papers, with the card below: 25 papers take 12,000 to
42,000 tokens each, about 25,000 in the middle; two theses of over 200 pages take 129,000 and 163,000.
So 200 papers take 5 to 7 million tokens. What is sent was 60 to 74 percent of the number shown; the rest is
the form of the answer and the answer itself, which a recorded model does not write at full length.
Not checked against the bill of a real service.
