# The slow library map: a summary of the problems

Date: 2026-12-24 · Status: found, none fixed yet · Solutions and details:
`docs/design/faster-map-2026-12-24.md` · Added on 2026-12-25: the rest of the app (8–37)

Opening the library map takes about 4 seconds for 20 papers, every time, also when nothing has
changed. Drawing it takes only 0.08 seconds; the rest is work done again at each opening.

Measured with version 0.2.1 on Windows, on a copy of a real library.

## What makes the map slow to open

1. **The same work is repeated.** At every word of every paper, the search for method names tries
   every possible length (2.1 s). When two papers are compared, the paragraphs that matter are chosen
   again and again (1.8 s). It grows with the library: with 150 papers these two steps take about
   70 seconds.
2. **The finished map is not kept.** It is made from the start at each opening.

## What makes a new paper slow to reach the map

3. **Texts are embedded one at a time.** 64 texts take 1.9–2.5 s; eight at a time they take about
   half a second on the same processor.
4. **The same text is embedded twice.** 95 % of the paragraphs (1490 of 1572) were already embedded
   for search.

## What looks wrong to a person

5. **Papers that were removed are still on the map.** Six of them, with an id in place of a title.
6. **The window is empty while the map is made.** Nothing says that it is working.

## Discover

7. **Discover starts only when its button is pressed.** The person waits for the sources and the
   embedding. The finished walk is kept, but "What links them" is worked out anew each time.

## Which matter most

- For opening the map: 1 and 2.
- For adding papers: 3 and 4.
- Smallest to fix: 5 and 6.

# The rest of the app: added on 2026-12-25

Every part of the installed app (0.2.0) was tried with its API model: 375 buttons, menus and keys.
Causes, solutions and tests: `docs/design/app-audit-2026-12-25.md`. Speed and function of each
control: `docs/design/app-audit-controls-2026-12-25.md`. Rules, tests and phases for all 37:
`docs/design/app-fix-plan-2026-12-25.md`.

## Wrong or broken: first

8. **The chat over the whole library fails** when the search finds a paper that was removed. It has the
   same root as problem 5.
9. ***Understanding* misses answers.** 12 of 19 right, *Facts* 19 of 19. Summaries fill the room and the
   passages are cut off.
10. **Two AI buttons give nothing with an API model:** *Suggest how to continue*, and *Explain* on a
    table. Very small answer limits are the likely cause.
11. **References are looked up again and again**, until the sources refuse. Nothing says so.
12. **The first setup can switch online sources off** by itself.
13. **Citations have no authors and no year** for papers added by a web address or as a PDF.

## Slow

14. **The start:** 2.4 s of loading page models before there is a window.
15. **Discover:** 261 s for one level, one request at a time, nothing shown until the end.
16. **Checking links:** up to 236 s.
17. **The Connected panel:** 0.9–1.7 s at each opening; nothing is kept.
18. **Every click in the library** waits 150 ms for no reason.
19. **The whole library list** is read again after each change; five times for one added paper.
20. **All summaries** are read again at each finished step.
21. **Page text and citation marks** are read again by each part that needs them.
22. **A matrix is not kept:** 27.5 s, and 22.1 s again.
23. **A question to the library:** 17–23 s, its steps wait for each other.
24. **Fast scrolling** drops frames. Cause not known yet.
25. **Zoom out, one page, two pages, split view:** about a second. Cause not known yet.
26. **Marks** are read twice after each change.
27. **The Zotero sheet** shows nothing for 2 s when Zotero is closed.
28. **Calls that are not needed** at the start, and constant asking for the model's state.

## Smaller

29. Escape stops working in a dialog when the pressed button disappears.
30. Copying text says nothing, also when it fails.
31. The second half of a question with two parts is dropped.
32. The explanation of a table may not see its cells.
33. Wrong or unclear texts in several places.
34. "arXiv:1706.03762" is not accepted.
35. Some controls have no name for screen readers.
36. Renaming a paper cannot be undone.
37. Translation from Persian keeps Persian digits.

## Which matter most here

- For right answers: 8, 9, 10 and 13.
- For speed a person feels: 14, 15, 17 and 18.
- Smallest to fix: 8, 12, 18, 29, 30 and 34.
