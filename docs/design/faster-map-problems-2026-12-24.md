# The slow library map: a summary of the problems

Date: 2026-12-24 · Status: found, none fixed yet · Solutions and details:
`docs/design/faster-map-2026-12-24.md`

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
