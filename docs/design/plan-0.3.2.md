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
| 7 | "Not stated" though the paper says it | Only the best 12 passages are read, cut short | Look in the whole text before saying so | to come | to do |
| 8 | A quote did not prove its answer | Only checked to stand in the passage | It must name what was asked | to come | to do |
| 9 | A vague answer about a method | As 8 | As 8 | to come | to do |
| 10 | Wrong meanings of symbols | not known | to come | to come | to do |
| 11 | Symbols shown as raw text | not known | to come | to come | to do |
| 14 | "0 already in your library" | not known | to come | to come | to do |
| 15 | A critique was missing | not known | to come | to come | to do |
| 16 | Open papers were not downloaded | not known | to come | to come | to do |
| 17 | Two long papers slow in the table | Measure first | to come | to come | to do |
| 18 | Numbers with a remark skipped | Said to be fixed in 0.3.1 | Confirm only | to come | to do |
| 19 | "100" found "1000" | not known | to come | to come | to do |
| 20 | Dragging over an equation | not known | to come | to come | to do |
| 21 | Damaged text in quotes | not known | to come | to come | to do |
| 22 | One topic for a large library | not known | to come | to come | to do |
| 23 | 8 minutes to prepare | Measure first | to come | to come | to do |
| 24 | The AI service was used unasked | not known | to come | to come | to do |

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

## Not in this version

Levels of the map, zooming into groups and other views: not decided.
