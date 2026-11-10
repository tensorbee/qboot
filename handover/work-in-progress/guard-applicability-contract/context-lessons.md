# Context compiler lessons from this unit

The whole-checker helper exceeded the unchanged cap at 8,570 estimated tokens and
made no model call. Splitting a pure field selector from existing provenance APIs
reached 4,676 estimated / 2,175 actual prompt tokens. This is development-helper
research; qboot did not generate that helper task or qualify a complete feature.

The first selector passes behavior tests but violates SemanticIssue.path's documented
JSON-pointer meaning. Type signatures alone were insufficient: the return DTO's
field documentation is part of the API contract. A separate holdout catches the
fault without editing the frozen original behavior test. The final original repair
uses the exact DTO declaration and actual failure, preserving the whole candidate,
original selected specification and original tests. It changes only issue path
literals and passes eight deliberate source mutations after independent review.

Future task compilation should include versioned callee signatures and the semantic
field documentation of relevant input/output types within approved read scope.
Compiler/test diagnostics should retain exact focused failure spans with provenance,
not just an agent's summary. Engine-authored repeated captions may be removed only
when their complete authoritative source remains; opaque task handles that no output
uses do not need to be echoed. Source requirements, tests and current candidates
must not be clipped to fit. Check the complete serialized native request before a
call; budget failure is evidence that the task/context needs another decomposition.

This unit did not change the general project task-context compiler or its approved
read scope. Its automatic API-witness selection and whole-feature qualification
remain future work; manually curated helper cards are not substitutes for them.
