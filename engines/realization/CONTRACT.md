# Realization engine — contract

Version: 0.1.0      Stability: experimental      Tier: T1
Crates: `ep-realization-contract` (types), `ep-realization` (the Phase 1 stub)

## Purpose

From a selected method of a paper to a plan the Lab can run: a protocol, a notebook, a simulation plan or a derivation, each step with the paper's words it rests on, and what the paper does not say. In Phase 1 only this contract and a stub exist (P1.M7.BRG.2); the Lab registers the real engine in Phase 2 (REA.F). The Reader does not register the stub, so it does not show *Make an experiment from this method*; a host that has the command on its bus turns it on (`host_bridges`).

## Commands

`realization.from_selection`: `FromSelection { paper, text, rects, kind? }` → `RealizationPlan { id, kind, title, steps: [{ text, quote, page?, inferred }], missing }` (read). `kind`: `protocol | notebook | simulation_plan | derivation`.

The stub answers `not_available` (or `empty_selection` for an empty selection).

## Errors

- `not_available` — the Lab is not installed, or this is the Phase 1 stub.
- `empty_selection` — nothing was selected.

## Changelog

- 0.1.0 (2026-12-13): `from_selection` as an experimental contract with a stub (P1.M7.BRG.2, plan C12).
