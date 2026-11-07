# Guided interview diagnostic — not qualification

Two real local-Qwen runs through qboot's Engine and normal review loop, 6 November
2026. A fresh project; the original stopped Sprint 0 pilot is untouched. No code,
LLD, task plan or design approval was produced. Accepted Qwen helper count stays6.

The default run reached its3000-token allowance with reasoning and INCOMPLETE
JSON, then stopped without publishing a round. The old diagnostic incorrectly
said the whole allowance was reasoning; the retained log has partial content.
The next run explicitly persisted reasoning_effort=low in this experiment only,
using a value advertised by the model's own /api/show response. Global/user/pilot
settings were not changed. Native metadata advertises false/low/medium/xhigh,
defaultmedium; that is an observation, not cryptographic model pinning.

Low produced six questions plus one contradiction. A deterministic check caught
its contradiction.question='tmp:4'; normal Qwen repair supplied an actual question.
Separate faithfulness and prose reviews ran. The old scripted owner answered by
category, which mismatched a database question and chose a default contradicting
its own email answer. The analyst correctly raised two mandatory contradictions;
G3 stayed closed. Full low interview/analysis elapsed900s. See calls.json for
actual per-call counts/timings; this is not an isolated latency comparison.

Independent inspection rejects this as feature/task quality evidence: recommendation
reasons were often absent, some options were not alternatives to the same decision,
a technical database choice was asked in Vision, and two questions repeated the
invitation uncertainty. Blind review did not catch all those weaknesses. The owner
script is also unsuitable for qualification. These are findings to improve qboot,
not requirements or gold data for a real application.

The next model contract requires recommendation_reason explicitly. Its exact text
is retained in the existing canonical why premise, so old v1 fingerprints remain
verifiable and changing a new reason changes the premise fingerprint. Vision
prompts now separate business intent from implementation choices and forbid tmp-ID
contradiction questions and duplicated decisions. Next experiments must use actual
QIDs/premises for owner answers, or stop after generating questions.

sources.tar.gz/source-hashes.json retain134 runtime/model/prompt/schema source files
from the experiment's earlier four-field contract. Other unchanged sources come
from the718-source plan-authority checkpoint. interview_try.bin is the exact owned
development executable (stored as data); later five-field and code-decision fixes
were not used by these calls. No current-implementation qualification is claimed.

Model controls reference: [Ollama thinking](https://docs.ollama.com/capabilities/thinking)
and [OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility).
