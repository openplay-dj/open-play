# Open Play laptop beta

**Decision pending.** Can a DJ who normally uses Serato take two local songs through a clean transition and reopen the saved set safely? The smallest useful release is a two-deck Apple Silicon practice session. No account, payment or controller is required. The DJ chooses the software and operates it. Open Play maintainers own release and recovery. The project owner decides whether to expand. Bystanders and owners of recordings must not be identified in reports.

[Beta plan](../../delivery/PUBLIC_BETA_PLAN.md) · [First mix](../QUICK_START.md) · [Results and reference evidence](observations.md) · [Acceptance criteria](acceptance-criteria.md)

## Order of work

1. **Now — engineering.** Private 162 has isolated renderer evidence for shared pitch, paused reopen and fallback. Check standalone startup and visible controls with a disposable profile. The later workspace changes still need packaging and a real Finder drop.
2. **Next — owner.** Only when ready, check paused and playing Sync, the bass exchange, timing, clicks and volume against the same section in Serato. Stop every deck. Keep the hardware session separate.
3. **Later — distribution.** Prove signed install and upgrade on an independent Mac, then seek owner approval for a three-person pilot. Hold after any serious failure. Four-deck endurance, controller routing, AI and full vendor compatibility are outside this first decision.

No listening, live vendor control, library transfer, invitations or publication of a new installer are implied. Keep raw media and proprietary evidence local. A profile backup needs its matching executable. The public and private profiles are separate.

## Outcome

The proposed threshold is two of three independent DJs completing a handoff without coaching within 15 minutes, all three safely reopening paused and two voluntarily returning within seven days. Record missing observations as unknown. Five downloads or passing checks cannot answer this question. No pilot results or owner sign-off have been recorded here. Eight bars and the two-beat stall threshold are proposed screening criteria.

## Traceability

<!-- product-acceptance:requirements-v1 -->
The [feature register](../../delivery/feature-registry.json) and [interaction inventory](../../research/interaction-requirements.json) remain the sources for vendor scope. [Reference index](reference-index.csv) groups every REQ ID under its existing feature. The 138 provisional ADD IDs already have [canonical IDs](../../research/requirement-addition-id-map.json). Do not count them twice. AUD-005 and SYS-006 lack numbered interaction examples. Multi-device drift stays separate. Inspect release provenance through the package receipt.

[Requirements](requirements.csv) narrow these references and the beta plan into local promises. OP IDs describe only these promises. Unlinked vendor behavior stays in the wider backlog. A scoped row does not accept a whole feature or Trello card. [Coverage](coverage.csv) records exclusions. [Checks](checks.csv) is the editable record. Use the Product Acceptance skill's render and check commands after edits.

Keep a failed run with its original source. Add the next result under the same obligation and name the reviewed version, observed outcome and evidence. A controlled source pass cannot sign off a native release. Source, comparison and reviewed build identifiers are recorded in [observations](observations.md).
