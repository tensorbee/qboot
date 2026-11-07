# Vision · Round 01

<!-- qboot:round layer=vision number=1 created=2026-11-07T02:20:44Z -->

<!-- qboot:question id=Q-VIS-001 category=actors priority=1 -->
**Can the coordinator edit the checklist items (add, remove, reorder) through the app, or is the checklist fixed and defined outside the app?**

Why: This decides whether the coordinator role includes checklist-management actions, which changes the scope of what the app must support and what the pilot-user view looks like.

Why this is recommended: The intake purpose says the app 'tracks which pilot users have finished an onboarding checklist.' Tracking completion is a different job from managing the checklist. Starting with a fixed checklist keeps the first version small and matches the stated purpose without assuming extra capability.
Proposed default: The checklist is fixed; it is defined outside the app (e.g., in a config file) and not editable through the UI.
Options: The checklist is fixed; it is defined outside the app (e.g., in a config file) and not editable through the UI. · The coordinator can add and remove checklist items but not reorder them. · The coordinator can add, remove, and reorder checklist items.
Blocks: vision:actors, vision:goals, vision:non-goals
<!-- /qboot:question -->

<!-- qboot:answer id=Q-VIS-001 -->
<!-- /qboot:answer -->
