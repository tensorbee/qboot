# Independent controls to freeze before the coding trial

1. Literal expected six tuples for two surfaces, two skills and one guard, including
each family/index and exact order. Do not compute the oracle with the same loop.
2. Guard-only and skill-only literals; a nonempty guard population cannot disappear
when no skills exist.
3. Exact 4,096 boundary accepted, 4,097 refused even with a larger caller limit; lower
caller cap refuses the whole population, never returns a prefix.
4. Addition and multiplication overflow return Err before allocation. A zero
surface count does not hide registry addition overflow.
5. usize::MAX surfaces with both registry counts zero returns an empty vector
within the owned harness timeout. Zero limit/zero total succeeds.
6. Add independent production-consumer controls that select original observed guard
IDs not chosen by a caller, preserve all original task/path pairs and invalidate
held population capabilities on source bytes or permission changes. Read-only and
writable inspection allocate no identities, perform no model calls, writes or
permission repair.

After a genuine runtime red and exact Qwen result review, source faults that omit
a guard family or disable the hard limit must fail the frozen tests, with durable
originals and exact restoration. The helper controls do not substitute for the
production-consumer/freshness controls.
