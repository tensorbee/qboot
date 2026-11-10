# Next implementation unit: complete applicability population

The existing borrowed `SurfaceAssuranceInputs` binds one exact retained task/path
to all original inputs. Single-skill and single-guard producers exist, but a caller
can still inspect only its chosen entries. No complete-population capability exists.
A passing individual proposal therefore cannot establish complete applicability.

Add a small read-only population capability derived by the Engine from the exact
retained classification, original task/path pairs and all observed registry IDs.
Enumerate each required pair and every observed skill/guard identity without model
selection. Bind each entry to its full original value hash and parent/task witness.
Missing registries, unanswered classification questions and unknown classifications
remain explicit blockers. An empty registry never proves that security/workflow
requires no new guard. No write, model call, recovery or permission repair belongs
to population inspection.

Initially provide inspection and freshness only. Composition must separately consume
exact retained reviewed proposals through their existing strict readers, require
one result per enumerated identity, reject duplicates/omissions/foreign pairs or
registry versions, and preserve uncertain owner decisions. Applicability is still
not clause completeness, guard duty coverage, fixture meaning, proof, promotion,
plan approval or execution. Do not add a UI control before the usable flow exists.

Independent contract controls before implementation: an unselected observed guard
still appears; all parent task/path pairs appear exactly once; source/registry edits
and mode changes invalidate a held population; a writable inspection does not alter
files or allocate identities; zero entries keep missing-coverage blockers. Do not
mirror an implementation loop as the only oracle. Exercise existing whole-task
contract and missing-registry fixtures. Actual source fault controls must fail when
an observed guard or a task/path pair is omitted.

This is a bounded implementation sequence under the approved M11 requirements, not
a new owner policy or an implemented capability. First finish and checkpoint the
current source-ID/evidence-support qualification.

A bounded Qwen leaf can enumerate structural unit indexes from counts, leaving all
source identity and authority in the Engine. The readonly prefix defines an index
(surface index, skill-or-guard family, item index). Order is surface, then all
skills, then all guards. Use checked addition/multiplication and refuse more than
4,096 total units or a lower caller limit before allocation; never truncate. Empty
results are structural only and cannot clear the Engine's coverage blockers.
Independent literal expected tuples, overflow/limit controls and no-omission source
faults must pass before integration. This leaf alone is not complete applicability.
