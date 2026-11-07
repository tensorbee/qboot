The first capture stopped after copying evidence, before creating a source archive
or manifest: the derived script referenced the removed `after` local variable.
The script was corrected to load the current Linux input list explicitly. Resume
accepts existing copied logs only if their bytes equal the original source logs;
it never overwrites a differing file. A completed manifest still prevents reruns.
This was capture bookkeeping, not a failed application or model check.
