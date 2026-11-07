# Wiki provenance follow-up, 7 November

Source: [Karpathy, LLM Wiki](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f),
read on 7 November 2026. This is an idea source, not authority over qboot policy.

The reference separates immutable raw sources, maintained synthesis and a workflow
schema. Its ingest/query/lint cycle and separate index/history support accumulated
knowledge rather than repeated reconstruction.

For qboot, extend the approved provenance model into a dependency trail:
document receipt or committed answer event → cited claim → draft artefact →
reviewed LLD → task plan. A correction should identify dependent records as stale
before they can authorize new execution. Approved artefacts still use their normal
review and approval gates. A successful quote lookup alone cannot establish that
a source supports a claim; unresolved meaning needs the operator question workflow.

The current generation continuation supplies only the asked-question part of that
trail. It preserves actual question blocks and their committed production origin.
It does not implement typed answers, synthesis, wiki maintenance or dependency
invalidation across the entire project. Those remain work in specs 16/17 and the
M11 execution plan.
