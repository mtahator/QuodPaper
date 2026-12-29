# ADR-020: One service for all work, a check of its model for equations, and a limit for each paper

Status: **accepted for the work branch** (the founder approved the plan of 0.3.1 on 2026-12-27)
Date: 2026-12-27, changed 2026-12-28 (points 4, 5 and 8: connections use every equation a model has looked at)
Changes: ADR-019, point 7 ("there is no default" and "never in the background")

## Context
ADR-019 kept the check of equations by a picture model apart from all other work: no default, only one equation at a
time, only on request. Three things are different now:
- The founder wants a connected service to do **everything**, and *Custom* for those who want to choose.
- Connections use proven formulas only (plan of 0.3.1, phase 2). Without help, most formulas are left out.
- A test on whole papers measured what this costs: about 11,200 tokens for an equation that is sent. Nothing in the
  app counted tokens or stopped at a limit.

## Decision
1. **A newly connected service does all work, equations too.** The step that connects it says in one line that
   pictures of equations are sent. The choice is written as a route, so the engine still has no default of its own:
   without a route, nothing is sent.
2. **Services that were connected earlier keep their choices.** Equations are not switched on for them.
3. **The model for equations is tried first**, on 4 made-up equations that ship with the app and hold nothing of the
   person's papers. It is *suitable* when at least 3 are right, none that was right is spoiled, and the median time is
   under 30 seconds. A fault of the network, the key or the account is no verdict, and nothing is kept.
4. **The same trial gives a second verdict: good enough for connections.** It needs all 4 equations to say at the end
   what is printed; faults of style and slowness do not count. *Suitable* decides about every word that calls a
   model reliable, and whether *Enhance all* comes with a warning. A model with neither is never used by itself; the
   person can still use it by hand, for one equation or for the whole list, with that warning.
5. **Correcting equations may run by itself in one place: while connections are built.** Only with a model that
   is good enough for connections, only after the person said yes once to a card that names the number, the tokens and
   the service, at most 3 equations of a paper, and only up to the limit of the paper.
6. **Each paper has a limit of tokens** for all services together: 100,000 unless the person picks another. Models on
   this computer are not counted. Work that runs by itself stops at the limit. Work the person asked for is never cut
   in the middle: the app asks before its first request.
7. **What a paper kept offline means does not change.** It is never sent, and *Air-gapped* wins over everything.
8. **Connections use proven equations, those a model has looked at, and those the person edited or
   confirmed** (founder, 2026-12-28; before: proven ones only). Any other reading of the app that is not proven is not
   used. LaTeX that cannot be drawn is never used, and of a doubtful box only what the person wrote, because they wrote
   the whole formula. A link that rests on an unproven equation says who read, wrote or confirmed it, and the map counts each kind apart. Links compare what formulas say, not how they are set.

## Alternatives considered

| Way | Why not |
|---|---|
| Equations stay switched off after connecting | the founder asked for one press that does everything |
| Equations switched on for services connected earlier | the person was never told that pictures are sent |
| Trust the name of a model | names change every month, and the same model is slow on one server and fast on another |
| A second limit, for connections only | two numbers for one bill; nobody could say which one stopped the work |
| Cut an answer at the limit | the tokens are spent and the person has nothing |

## Consequences
- A model can pass a check of 4 equations and still be weak. Its result is never called *Sure* unless the rule of
  ADR-019 proves it, but in connections a wrong reading can now lose a link or make a wrong one (measured in the plan of
  0.3.1, phase 2). The link says that it rests on a reading that is not proven.
- Tokens are those the service reports. A service that reports none is estimated, and the app says *about*.
- A question to the whole library names no paper, so its tokens are counted for none.
- One answer over several papers is shared among them in equal parts, which is not exact.

## Changed on 2026-12-29: three modes
The founder wanted one page that says which model does what. *Everything* and *Custom* are gone from Settings; the steps
that connect a service still offer them.

- **Local** has the models of this computer and of servers at home, **API** the services elsewhere, **Hybrid** all.
  Each mode keeps its own choices.
- The chat may have several models, and new chats begin with the one chosen last. Every other kind of work has exactly
  one, or is off.
- A model that does not answer is never replaced by another one. The person sees the error.
- Points 1 to 8 above stay as they are.
