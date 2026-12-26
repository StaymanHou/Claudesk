---
stage: design-priors
state: active
updated: 2026-12-26
---

# Design Priors — Claudesk

Terse, transferable statements of how the operator resolves recurring **product-design** tradeoffs, each paired with its *why*. Directional and overridable, never decisive. See `~/.claude/CLAUDE.md` → "Design priors (GLOBAL)" for the consult/capture contract and `arch.md` → "File Schema: Design Priors Format" for the schema.

---

## group-surfaces-by-the-question-they-answer

**Axis:** information architecture (ordering / grouping of sibling surfaces)

**Lean:** Order sibling surfaces — tabs, panels, menu items — by **which question the user is
asking when they reach for them**, not by feature similarity, not by implementation kinship, and
not by raw frequency of use. Surfaces that answer *orientation* questions ("where am I?", "what am
I trying to do?") lead; surfaces that answer *execution* questions ("how do I change this?")
follow.

**Decision rule:** For each surface, finish the sentence *"I open this when I want to know ___"*.
Group by the answer, then order the groups orientation-first. ⚠️ When two surfaces are
technically similar but answer different questions, the question wins — and when two are
technically unrelated but answer the same question, they belong together.

**Why:** The user arrives at a tab row with a question already formed, not with a feature in mind.
An ordering that groups by *what a surface is built from* asks them to translate their question
into the implementation's vocabulary before they can find anything — a tax paid on every glance,
which is exactly the cost Claudesk's "attention is the scarce resource" thesis exists to avoid.
The failure is quiet: a similarity-grouped row is never *wrong*, it just makes the common case one
beat slower forever.

**Origin:** F-a WP3 verify-human (2026-09-22) — the operator moved the new **Prompt** panel to
**second** position, directly after Docs, rather than beside Terminal (its technical sibling: both
talk to Claude Code) or beside Editor (the higher-frequency neighbour). The resulting row groups by
question: **Docs** = *where is this project?* and **Prompt** = *what am I asking for?* both
precede **Editor / Diff / Terminal** = *how do I change it?*. ⚠️ **Inferred at the time and
deliberately left UNWRITTEN through WP3 and WP4** — the reposition was made without a stated
principle, and the capture contract is propose-never-auto-write, so the gap between the agent's
inferred why and the operator's actual why was preserved rather than closed by guesswork. Raised
again at the WP4 close with the inferred why stated explicitly and the alternative ("it was just
placement, drop it") offered; **the operator ratified the why as written** (2026-09-22). Related:
[[new-surface-must-earn-its-place-against-existing-ones]] — that prior decides *whether* a surface
exists, this one decides *where it sits* once it has earned its place.

---

## operator-helpful-friend-misfiring-as-offswitchable-setting

**Axis:** opinionated-defaults-vs-config (anti-persona-aware)

**Lean:** When a behavior clearly helps the operator's own setup but would misfire on a friend-user's divergent setup, ship it as an **off-switchable setting defaulting to the operator's benefit** — not as a hard behavior change, and not omitted for safety.

**Why:** Claudesk is built for the operator's exact workflow (single-monitor, the scenario-3/4 "leave Claudesk to monitor CC elsewhere" pattern) but is open-sourced to friends whose setups diverge (e.g. multi-monitor, where a blur-triggered auto-summon misfires because macOS gives no "visible on the other display" signal). A setting that defaults ON for the operator resolves the tension without a vision reversal and without handing the primary user a worse default. The operator gets the helpful behavior out of the box; the divergent friend turns it off.

**Origin:** M5 WP5 spec (2026-06-27) — PiP auto-summon/dismiss adopted as an opt-in setting (default ON) rather than hard behavior, specifically because multi-monitor friend-users would hit the blur-misfire the operator never will.

---

## explicit-selectable-mode-over-inferred-mode

**Axis:** opinionated-defaults-vs-config (legibility of state)

**Lean:** Prefer a **legible, directly-selectable control** over state that the user can't see and set. Two faces of the same lean:
- **Inferred → explicit.** When a mode is *inferred* from how the user arrived at a state — and that inference can produce an unreachable, confusing, or dead-end state — make it an explicit control (e.g. a tri-state Off/On/Auto) rather than patching the inference rules to cover the edge cases.
- **Continuous → discrete.** When a control's real use is **switching between a small set of intents** (not fine-tuning), prefer a few **directly-selectable presets / collapse states** over a continuous free-drag/slider — even at the cost of fine precision. A continuous control makes the user *operate a mechanism* (aim, drag, judge) on every switch and stores opaque "where did I leave it" state; discrete presets model the intent and stay predictable. (Add the continuous escape hatch later only if a real precision need surfaces — reversible follow-up.)

**Decision rule (the load-bearing one):** the choice is a **risk-surface-vs-value** calculus, not just a taste/legibility call. When a feature's value is *unclear or low* — e.g. a friend-request the operator doesn't personally need — prefer the **lower-UI/UX-bug-surface implementation** and don't take on the broader failure surface the "richer" version drags in. The richer continuous/inferred version isn't merely less legible; it has *more ways to break* (in WP3: 0-width reflow, nested-drag-handle mis-grabs, drag-timing-vs-fit races) — and that bug surface isn't worth paying down for an uncertain payoff. Prove the value at the low-surface version first; escalate to the richer one only when demand is real.

**Why:** Surfacing state beats inferring it, naming a few intents beats exposing an infinite range — and capping the bug surface beats chasing precision nobody asked for. In the M5 WP5 PiP case, the panel's regime (manual-pinned vs system-driven) was inferred from a hidden `origin` flag (Manual vs Auto, set by *how* the panel was shown) plus a `manual_off` suppression flag — which combined into a dead-end where, once the user touched the toggle, there was no gesture to return to the auto-summon+auto-dismiss regime without relaunching. An explicit Off/On/Auto control the user sets directly is legible (you can see + pick the regime), has no unreachable states, and removes the side-effect bookkeeping. In the M6 WP3 case, the friend's real need was attention-switching between "CC focus / editor focus / balanced" — a free-drag divider would force him to operate a handle and remember a pixel, *and* add a second nested drag handle next to the file-tree rail, *and* open up a wider reflow/timing bug surface (0-width fit, drag-vs-fit races) — all for a feature the operator doesn't personally need and whose value was unproven. Collapse toggles + a few ratio presets model the three intents directly, were less code than the drag clone, and cap the bug surface until the value justifies more. Consistent with the project's standing "make the state visible, not inferred" leanings (the drive-mode selector in the workspace header; the status dot reads the hook channel, never PTY-scraped inference — vision Core Principle 2).

**Origin:** M5 WP5 verify-human (2026-06-27) — the operator rejected three boolean-patching fixes for the manual-off-can't-return-to-auto dead-end in favor of "give that toggle 3 states: off, on, auto." Broadened M6 WP3 spec (2026-06-27) — the operator reframed a planned free-drag split divider into discrete collapse-toggles + 3 ratio presets, specifically for predictability and to avoid nested drag handles. Related: [[operator-helpful-friend-misfiring-as-offswitchable-setting]] (the same M5 feature; that prior is about the *default*, this one about *surfacing the mode explicitly*).

---

## new-surface-must-earn-its-place-against-existing-ones

**Axis:** focus-vs-breadth (anti-redundancy / "lite over featureful")

**Lean:** Before building a NEW surface (panel, window, indicator, view) that overlaps an already-shipped one, force it to justify itself on what it can do that the existing surface **cannot** — and scope the new surface down to *exactly that irreducible non-overlap*, cutting everything the existing surface already covers. A new surface that delivers a strict *subset* of an existing one is redundancy, not a feature, no matter what the roadmap says. If the unique core is "capability," build that capability; if it's only *location / ambient presence / zero-allocation*, build the **minimal** thing that exploits the location and nothing more.

**Decision rule:** (1) List what the new surface would do. (2) For each item, ask "can the existing surface already do this (or be made to, cheaply)?" (3) Keep ONLY the items that are genuine non-overlap; if the *only* survivor is "it's in a place the user already looks," that's a real-but-narrow virtue → ship a minimal ambient/actuator version, not a second dashboard. (4) If nothing survives, cut or defer the surface — the roadmap is editable; a subset-surface is the opposite of "lite." Cost reminder: two overlapping surfaces must *always agree* — that's ongoing sync code + a second place every bug shows, paid forever.

**Why:** Claudesk's thesis is *attention is the scarce resource* and *lite over featureful* (vision Core Principle 1). Two surfaces showing the same thing split the glance and double the maintenance for no new information. The menu-bar item (M7) was planned as a third status surface (dot + popover list + navigate-on-click) — but PiP (M5) shipped unconditionally and, in `On`+`minimal`, already delivers a near-zero-pixel, all-Spaces, over-fullscreen, always-on aggregate-status surface. Capability-by-capability the menu bar was a strict *subset* of PiP. Its ONE irreducible edge was **location**: the menu bar is a strip the user already passively watches all day, present even at zero workspaces, requiring no summon and no allocated screen region. So M7 was shrunk to exploit *only* that: a single 2-state ambient **alarm** ("is any project AwaitingInput?") + a right-click **actuator** menu (Show/Toggle-PiP/Quit — acts on the app, which display-only PiP can't) — and the popover/list/navigate half (the part that re-implemented PiP) was cut wholesale, deleting the `tauri-plugin-positioner` dep, the popover webview, and its blur-probe risk. An alarm + an actuator do not overlap a display dashboard; a second dashboard would have.

**Origin:** M7 spec debate (2026-06-29) — the operator pushed back that the planned menu-bar status item looked redundant after PiP shipped, rebutting each claimed virtue (always-on, zero-pixel, system-wide reach) as already met by PiP's `On`/`minimal`/all-Spaces behavior, and noting "the roadmap can always be changed." Agreed; M7 was shrunk to center solely on the one surviving virtue — *"the menu bar is a surface you're already looking at, passively, all day"* — yielding an ambient 2-state alarm + actuator menu, with the PiP-duplicating popover/list/navigation cut. Related: [[explicit-selectable-mode-over-inferred-mode]] (its risk-surface-vs-value rule — prefer the lower-surface version when value is uncertain — points the same direction: cut the high-surface popover half).

**⚠️ BOUNDARY (added 2026-07-31) — this prior does NOT license removing half of a symmetric pair.** See [[paired-actions-need-paired-affordances]]. Misapplied at M10.9 WP3.5b to justify shipping no uninstall button; the test that would have caught it is *"does the thing I am cutting OVERLAP an existing surface, or is it the INVERSE of one?"* Overlap → scope down. Inverse → it is a counterpart, and cutting it leaves a hole.

**Recurrence (M9 WP6b-2 Phase 3, 2026-07-14) — the prior fired again, on tabs.** WP6b-2 shipped a **Custom** date-range tab; its 1-day case reused the Day view's exact render path (`ViewportProvider` + `DayTimeline`), making "Custom(1-day)" a strict subset of "Day" reached via a second tab. At verify-human the operator applied the decision-rule unprompted — "the custom range view can be merged into the Day view" — and chose to **fold the single-date case into Day (Day gains a date picker + prev/next), drop the Custom tab, and make genuine multi-day spans purely WP6b-4's concern** (multi-day is a real non-overlap → it earns its own surface, the multi-day timeline; the redundant 1-day tab does not). Tab bar collapsed Day·Week·Month·Custom → **Day·Week·Month**. This also retired the backlogged WP6b-3 (Day-nav = the new Day date picker). Same principle as the menu-bar cut: a surface that duplicates an existing one's output is redundancy; keep only the irreducible non-overlap (here, multi-day) and merge the rest. Confirms the prior generalizes beyond windows/panels to **tabs/views within one surface**.

---

## paired-actions-need-paired-affordances

**Axis:** discoverability (the boundary condition on anti-redundancy)

**Lean:** When a surface offers an action in one state, the **inverse** action in the sibling state gets an affordance of the **same kind** — a button pairs with a button. Replacing one half with prose that points at a control somewhere else ("to remove it, turn off X above") is not a lighter version of the affordance; it is an absent one. This holds even when the inverse action *also* has another trigger: a second entry point is cheaper than an undiscoverable one.

**Decision rule:** before cutting an affordance under [[new-surface-must-earn-its-place-against-existing-ones]], ask **"does this OVERLAP an existing surface, or is it the INVERSE of one?"**
- **Overlap** (it duplicates output another surface already shows) → scope it down or cut it. That is the anti-redundancy prior doing its job.
- **Inverse** (install/uninstall, enable/disable, add/remove, open/close) → it is a *counterpart*, not a duplicate. Cutting it leaves a hole, and the hole is invisible to whoever cut it, because they know where the hidden trigger is.

The tell that the anti-redundancy prior is being misapplied: the thing being cut has **no overlap** with any existing surface — what it has is a *trigger located elsewhere*. "The user can already do this via X" is a statement about reachability, not about redundancy.

**Why:** Destructive and constructive actions are read by the same person on the same screen, and asymmetry between them reads as *absence*, not as restraint. In M10.9 WP3.5b the `absent` state showed a pressable `[Install…]`; the `managed` state showed a sentence pointing at a checkbox in a different group. Everything worked — the toggle really did open the dialog — and the operator still looked at the panel twice and asked "where's the uninstall wizard?" That is the affordance failing, not the reader. The cost of the missing half is paid by the user every time; the cost of the extra button is one render branch.

There is a second, sharper reason for the destructive half specifically: a user who cannot *find* the uninstall concludes the thing cannot be uninstalled, which is precisely the fear that stops people trying software in the first place — the same fear the companion repo's standalone `uninstall.sh` and this milestone's "easy to uninstall" invite copy exist to answer. Hiding the exit undoes the reassurance.

**Origin:** M10.9 WP3.5b Phase 3 verify-human (2026-07-31). The uninstall was built toggle-triggered only, and "no standalone uninstall button" was written into the spec's Out of Scope citing [[new-surface-must-earn-its-place-against-existing-ones]] — a decision taken unilaterally and never surfaced as a question. The operator, after reading the panel twice: *"There should be a 'uninstall & disable' button as a 'pair' of the install button."* Resolution: **both** entry points (operator's choice) — a `[Uninstall & disable…]` button in the managed row plus the existing toggle interception, with the trigger passed explicitly because `[Cancel]` means something different on each path. Related: [[explicit-selectable-mode-over-inferred-mode]] (a route the user must infer is the same failure as a mode they must infer); bounds [[new-surface-must-earn-its-place-against-existing-ones]].

*(Operator: the inferred **why** above leans on **symmetry**; the alternative framing offered at capture was **discoverability of destructive actions** specifically. Both are written — symmetry as the rule, destructive-exit as the sharper sub-case. Sharpen or drop either when you next touch this file.)*

---

## primary-surface-is-zero-ceremony-not-a-mode

**Axis:** interaction-friction on a primary surface (attention / focus)

**Lean:** The app's **primary** interaction surface must be **zero-ceremony** — a continuous view that emerges directly from navigation (zoom / pan / scroll), not a **mode or gate the user operates** to reach the view they want. A mode-tax on the *primary* surface is a defect **even when the mode is legible and directly selectable**. (On auxiliary / config / setup surfaces a mode is fine — this fires only on the primary surface, the one the user is *in* to do the core work.)

**Why (⚠️ INFERRED — pending operator sharpening; captured propose-never-auto-write, directional + overridable):** Claudesk's thesis is *attention is the scarce resource* ([[claudesk-philosophy]], vision Core Principle 1). The primary retrospective/working surface is where the user spends attention continuously, so any setup step between "I'm here" and "I see what I want" is friction paid on every use. A continuous emergent view (the range is a function of where you've zoomed/scrolled, bounded only by data) removes that step entirely; a mode makes the user *operate a mechanism* before the surface is useful. **The distinction the operator flagged as the why worth sharpening:** this does NOT contradict `[[explicit-selectable-mode-over-inferred-mode]]` — that prior governs the *legibility of a mode that exists* (make it selectable, not inferred); this governs *whether a mode should exist at all on a primary surface*. The D1 range-mode was legible AND directly selectable (an explicit start→end picker) and was STILL rejected — because the cost wasn't legibility, it was the ceremony of having to set a mode on the surface you navigate constantly. The two priors sit on orthogonal axes: legibility-of-a-mode vs. friction-of-having-a-mode-at-all-on-a-primary-surface. *(Operator: refine this why + the "what counts as a primary vs. auxiliary surface" boundary when you next touch this file — the inferred cut is "primary = the surface you're in to do the core work; auxiliary = setup/config you visit occasionally".)*

**Origin:** M9 WP6b-4 verify-human (2026-07-15, real trackpad). The Day view was built as a "range-mode" (design-decision D1: single-day by default; multi-day is a mode you enter by typing a start<end range in the picker). The operator rejected D1 on the real trackpad — in single-day view, zoom-out stopped at the 24h day and wouldn't reveal adjacent days; you had to go back to the picker and re-type a wider range. Re-spec'd into a continuous, no-mode, video-editor-style flexible timeline (zoom/pan hour→day→week→multi-day, no gate; the picker demoted to a reactive readout + jump-to). `SURFACE-2026-07-15-M9-DAY-VIEW-AS-PRIMARY-FLEXIBLE-TIMELINE` (resolved); implementation memory `[[day-view-flexible-timeline-model]]`. Related: [[explicit-selectable-mode-over-inferred-mode]] (orthogonal — see the Why), [[new-surface-must-earn-its-place-against-existing-ones]] (both serve the attention-is-scarce / lite thesis).

---

## gate-substrate-dependent-feature-class-behind-default-off-opt-in

**Axis:** focus-vs-breadth / anti-persona (audience-segmentation)

**Lean:** When a whole **class** of features is *inapplicable* (not merely misfiring) for a secondary audience because it depends on a **substrate that audience doesn't have**, gate the entire class behind a **single opt-in, default OFF**, where OFF makes the app **byte-identical** to one that never had the class (no dead affordances — no empty tabs, no greyed controls, no menu items pointing at absent files). Pair the gate with a **one-time, dismissible, evangelistic on-ramp** that invites the secondary user to adopt the substrate. Don't build the class *for* the secondary user, don't distort the roadmap for them — but don't let them see it as broken/empty either.

**Decision rule (the load-bearing one — the default is set by APPLICABILITY, not audience size):** The default state of a substrate-dependent feature class is a function of **whether it can function on a fresh install**, NOT of which audience is larger:
- **Inapplicable without a substrate a fresh install lacks → default OFF** (this prior). The features have nothing to act on for a substrate-less user, so OFF is the honest default that matches reality.
- **Applicable but might misfire on a divergent setup → default ON, off-switchable** (see [[operator-helpful-friend-misfiring-as-offswitchable-setting]]).

**Audience-size / adoption guesses do NOT set defaults** — the operator explicitly rejected the "default to whichever state is clean for the *larger* audience" rule (2026-07-20). Reason: applicability ("does it work without the substrate?") is an objective, checkable property of the feature; audience size is an unstable guess about adoption that changes over a project's life, so a prior built on it would mis-fire exactly when a future decision is hard (a substrate-dependent class where the operator happens to be the majority still defaults OFF — it can't function on a bare install).

**Why:** Claudesk's primary user has the custom workflow substrate (`~/.claude/skills/`); a secondary Claude Code user doesn't. Features that assume the substrate (Docs viewer, smart auto-resume, drive-mode selector, skill-buttons) aren't *reduced* for the secondary user — they're *inapplicable*. A dead affordance (empty Docs tab, greyed control) is the worst outcome for both: confusing for the secondary user, clutter for the operator. A default-OFF gate keeps the secondary user's app clean **and** keeps the primary user's tool undiluted (they opt in once — the operator is fine with a one-time conscious enable, so no environment auto-detection is needed). The evangelistic on-ramp turns "not for you" into "here's how to get it," converting a hard audience boundary into a soft, discoverable one at zero cost to the primary experience. Corollary constraints proven load-bearing in the M10.9 design: OFF must be *byte-identical* (the invariant that makes "no concession" honest rather than "a worse default for them"); and *enable* must be a pure app-state flip that touches nothing in the substrate's install location (`~/.claude/`) — because the operator's substrate is live-edited source, and an install-on-enable step would risk clobbering it (so "enable the UI" and "install the substrate" are strictly separate acts).

**Distinct from [[operator-helpful-friend-misfiring-as-offswitchable-setting]]:** that prior governs a *single behavior* that helps the operator but *misfires* on a divergent friend → default **ON** (operator's benefit), off-switchable. This one governs an *entire feature class* that is *inapplicable* without its substrate → default **OFF** for all, with an on-ramp. Different scope (one behavior vs. a class) and opposite default direction (ON-for-operator vs. OFF-for-all) — and the two together define the whole rule: **the default follows applicability (ON when applicable-but-annoying, OFF when inapplicable-without-substrate), never popularity.** Also related: [[new-surface-must-earn-its-place-against-existing-ones]] (same lite/anti-clutter thesis — a dead affordance is the clutter this prior forbids).

**Origin:** the 2026-07-20 "how do secondary non-workflow users experience Claudesk?" design discussion → Claudesk Milestone 10.9 (workflow-features opt-in gate: single `workflow_features_enabled` default OFF, OFF=byte-identical, enable=pure-UI-flip, one-time evangelistic invite, soft presence check, one-click disable) + the vision §Target Audience two-tier refinement (workflow-independent lite-IDE core for any CC user + opt-in gated workflow layer). Candidate-why "default = clean-state-for-larger-audience" was explicitly rejected in favor of the applicability rule (operator, 2026-07-20). See `roadmap.md` → Milestone 10.9 + Revision 2026-07-20.

---

## set-a-spawn-time-choice-where-the-spawn-is-chosen

**Axis:** interaction-friction / control placement (attention)

**Lean:** When a setting is **consumed once, at the moment a thing is created** (process spawn, session start, job submit) — and cannot be changed for that instance afterward — put its control **where the creation is chosen**, not on the created thing. Two consequences fall out: the choice is actionable at the only moment it matters, and the value becomes **legible across all candidates at once** (a column) instead of one-at-a-time on whichever instance is currently focused.

**Corollary — a per-item control on a list surface should be a compact READOUT that becomes editable on demand, not a permanently-live editor.** With many rows, an always-live input on every row is noise on the surface the user glances at most; a label + click-to-edit keeps the list quiet while keeping the value readable without interaction. This does NOT weaken [[explicit-selectable-mode-over-inferred-mode]]: the part of that prior which governs here is *the active value is visible without interaction* — only the **edit affordance** is behind a click, never the state itself.

**Decision rule:** ask **"when is this value read, and can the user still change it then?"**
- **Read at creation, immutable afterward** → the control belongs on the *creation* surface (picker/launcher/list row). Placing it on the created instance makes it look live when it is not, and forces the user to find the one instance to see the value.
- **Read continuously / live-reconfigurable** → the control belongs on the instance (that is where the effect is observable).
- **Tie-breaker:** prefer the surface where the value can be **compared across candidates**, since that is where a wrong value is most likely to be *noticed*.

**Why (⚠️ INFERRED — pending operator sharpening; captured propose-never-auto-write, directional + overridable):** The CC model override is applied as `--model` at spawn and is fixed for that process's life. Built first on the workspace header, it sat on the *running* session — the one place it could no longer affect anything — and was visible only for the centre-stage workspace, so across 20+ rotating projects you would have to open a project to learn which model it uses. On the picker row it is read at the moment of choosing, and every project's model reads as a column, so the exceptions stand out. This also matches the feature's own origin: the problem being solved was *"you forget to switch models back"* — a forgetting problem, which a scannable column addresses directly and a per-instance control does not. *(Operator: sharpen the why + the boundary if this generalizes — the inferred cut is "immutable-after-creation settings belong on the creation surface"; the untested edge is a setting read at creation that is ALSO live-reconfigurable later, which may want both.)*

**Origin:** M11.5 WP1 Phase 2 verify-human (2026-07-31). The control shipped on the workspace header and the operator rejected it outright — *"I don't like the UI/UX. Can the selection be here? share the same row of each workspace title and align to the right side?"* — with a picker screenshot. Clarified to **picker row only** (explicitly not both surfaces: two homes for one per-project value would need a sync path, and there is deliberately no broadcast event for it) and **compact label, click to edit** (an input on every row judged too noisy at 20+ projects). Related: [[explicit-selectable-mode-over-inferred-mode]] (the corollary above bounds how it applies to a list surface — visible *state*, click-to-reach *editor*), [[primary-surface-is-zero-ceremony-not-a-mode]] (same attention thesis; that prior governs *whether a mode should exist* on a primary surface, this one governs *which surface a control belongs on*), [[new-surface-must-earn-its-place-against-existing-ones]] (its "two overlapping surfaces must always agree — sync code paid forever" cost is exactly why this was scoped to ONE surface rather than both).

---

## reuse-the-established-status-palette-before-inventing-a-hue

**Axis:** ambient-attention design (palette coherence / learned vocabulary)

**Lean:** When a new control expresses a state the app's **existing status vocabulary already encodes** (active vs. quiet, needs-you vs. ignorable), reuse that palette's **exact values** rather than picking a new hue — and map the **coloured** state to the **ACTIVE** case, not to whichever state the user deliberately chose. A near-miss hue is worse than an obviously different one: it reads as *almost* the status colour and quietly erodes the mapping the operator has already learned everywhere else.

**Decision rule:** ask **"does this app already have a colour for what this state MEANS?"**
- **Yes** → reuse it **verbatim** (copy the hex, or better, read it from the existing rule so the two cannot drift). Do not adjust it for taste, and do not pick a "similar" colour — similarity is the failure mode, not the goal.
- **No, and the new state is OPPOSED to an existing one** → this is [[semantic-distance-not-just-visual-distance-for-status-colour]]'s case: pick a different hue *family*, preferring one absent from the stylesheet.
- **No, and the new state is genuinely novel** → ordinary distinguishability is enough.
- **Which state gets colour:** the one that is **active/consequential**, not the one the user explicitly set. "The deliberate choice deserves emphasis" is an appealing intuition and it loses to the app's own palette — the user reads the new control with the vocabulary the rest of the UI taught them, not with the designer's rationale.

**Why (⚠️ INFERRED — pending operator sharpening; captured propose-never-auto-write, directional + overridable):** The supervisor toggle shipped with OFF coloured amber `#e0a853` and ON grey, on the reasoning *"OFF is the state the operator deliberately chose, so highlight it."* Both halves were wrong, and independently so. **(1) The mapping was inverted:** Claudesk's status dot already means ACTIVE with Claude brand orange (`.status-dot-running` `#d97757`) and QUIET with grey (`.status-dot-idle` `#6e7681`); a supervised workspace is the active case, so a user reading the badge with the dot's vocabulary read it backwards. **(2) The hue was a near-miss:** `#e0a853` appears nowhere else in the stylesheet, so it sat close enough to the dot orange to look like the status colour while not being it — the same erosion mechanism [[semantic-distance-not-just-visual-distance-for-status-colour]] identifies, arriving from the opposite direction (that prior warns against borrowing a *neighbouring* meaning; this one warns against *failing to borrow* an identical one). The deeper point is that a palette is a **learned vocabulary**: its value comes from being applied consistently, so every private variation costs a little of the whole system's legibility, not just that one control's. *(Operator: sharpen the why + the boundary when you next touch this file — the inferred cut is "reuse beats invention when the MEANING already has a colour"; the untested edge is a state that is *partly* like an existing one, where reuse might mislead more than a fresh hue.)*

**Origin:** M14 WP0 Phase 2 verify-human (2026-09-17). The operator's correction was *"use amber for on and grey for off, which would be consistent with our status dot indicator"* — naming the consistency requirement, not just the preference. Implementing it revealed the second error (the invented `#e0a853` vs the real `#d97757`), so the fix reads the dot's values **out of the stylesheet** and a mutation-proven guard now fails if the two are ever swapped or diverge. Related: [[semantic-distance-not-just-visual-distance-for-status-colour]] (the same axis, opposite direction — that one governs how OPPOSED states must differ, this one when a new state must REUSE), [[explicit-selectable-mode-over-inferred-mode]] (its "make the state visible" thesis; here the state was visible but spoke the wrong dialect).

---

## semantic-distance-not-just-visual-distance-for-status-colour

**Axis:** ambient-attention design (signal legibility under a glance)

**Lean:** When a new status colour's meaning is the **opposite** of an existing state's — "ignore me" against "needs you now" — pick a hue from a **different family**, not merely one that is *distinguishable* from it. Visual distance is the wrong acceptance test; semantic distance is the requirement. Two consequences fall out: candidate colours adjacent to the alarm hue are ruled out *even when they measurably differ from it*, and a hue that is **unused anywhere in the stylesheet** is worth more than a prettier one that sits near a colour already carrying meaning.

**Corollary — separate opposed states on two axes, not one.** Where the surface already encodes state with both colour and motion, give the opposed state a different hue *and* a different tempo (here: purple + a slow 3.2s breathe against blue + a hard 0.7s blink). One axis can be misread at a glance or by a colour-blind eye; two rarely are. This is cheap when the vocabulary already exists and should be taken by default.

**Decision rule:** ask **"if the operator glances for a quarter-second and reads this as the state next to it, what does it cost?"**
- **Cost is a false alarm or a missed one** → different colour *family*, plus a second axis. An ambient surface's whole value is that a glance is enough; a colour that borrows the alarm's urgency destroys that for every state, not just the new one.
- **Cost is cosmetic** (two calm states confused with each other) → ordinary distinguishability is enough.
- **Tie-breaker:** prefer a hue **absent from the entire stylesheet** over a nicer one near an assigned colour — an unused hue cannot inherit a meaning it was never given.

**Why (⚠️ INFERRED — pending operator sharpening; captured propose-never-auto-write, directional + overridable):** The operator's rejection was *"blue is for 'awaiting input' which need my immediate attention. background task don't need my attention."* The first attempt (teal) was chosen on distinguishability and **passed that test** — measurably different from orange, blue and grey at 9px — yet still failed, because teal reads as blue-*adjacent* and therefore inherits blue's urgency at a glance. The deeper cost is not that one dot is misread: it is that a "sort of blue" state which turns out to be ignorable teaches the operator that blue-ish means "probably nothing", which erodes the alarm itself. That is the one failure an attention surface cannot afford, and it is why this trades under a stricter rule than ordinary colour choice. Consistent with the menu-bar decision made in the same work package (background work leaves the tray glyph dark, because a lit glyph that does not need you trains you to ignore a lit glyph) — the same thesis on a different surface: **an attention signal's value is destroyed by false positives, not by being subtle.** *(Operator: sharpen the why if this generalizes past status colour — the inferred cut is "opposed meanings need different families, not just different values"; the untested edge is a NEUTRAL new state that is neither alarm nor calm, which may only need ordinary distinguishability.)*

**Origin:** M13.5 WP2 Phase 3 verify-human (2026-08-22). The `BackgroundWork` dot shipped as teal `#2aa198` and was rejected on sight — *"Don't use teal/blue. Use some other color. something distinct."* Rebuilt as purple `#a371f7`, chosen because it is absent from the whole stylesheet (`#6ea8ff` blue is the UI accent at 40 uses, `#e2c08d` gold already means git-modified, and orange/blue/grey are the other three dot states), then re-demoed side-by-side against a live blue alarm. Related: [[new-surface-must-earn-its-place-against-existing-ones]] (that prior governs *whether* a new state earns a slot — this one governs *how it must look* once it has one), [[operator-helpful-friend-misfiring-as-offswitchable-setting]] (considered and NOT applied: a status colour is either honest or not, so no setting is warranted — the over-infer guard).

---

## escape-hatch-to-the-os-over-in-app-infrastructure

**Axis:** scope / build-vs-delegate (edge-case coverage)

**Lean:** When an **edge case** falls outside what the in-app surface can handle cleanly, prefer a **one-click hand-off to an external app that already does it well** over building new in-app infrastructure to cover it. The in-app surface covers the common case well. The edge case gets a clear refusal plus a button that opens the file or project in the right external tool.

**Decision rule:** ask **"is this the common case, or an edge the in-app surface can hand off?"**
- **Edge case, and a capable external app exists** (default app, Sublime Text/Merge, Finder) → a refusal card or tab-row button that hands off. Do not build a server, codec path, renderer or protocol to absorb it.
- **Common case** → build it in-app. This prior does not justify pushing the primary workflow out to other apps. [[primary-surface-is-zero-ceremony-not-a-mode]] still holds for the everyday path.
- **Tie-breaker:** count the permanent surface the infrastructure adds (a listener, a port, a security boundary, a guard to maintain). If that surface exists only for the edge case, hand off.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-09-29, why not yet sharpened; directional + overridable):** The external app already does the edge case well. Any new in-app infrastructure is a permanent surface: code, security boundary and verification debt, paid forever for a case that is rare by definition. A one-click hand-off costs one button and cannot drift out of date the way a half-built in-app version can.

**Origin:** M16 WP1 probe (2026-09-29). WebKit will not load `<video>`/`<audio>` of 4 GiB or more over any custom URL scheme, and the real `scripture-reading` render is 4.86 GB. A loopback HTTP server would have covered it, but the operator **declined** it in favour of a 4 GiB cap plus an **"Open in default app"** tab-row button (R-4a/R-4b). The same lean was already visible in keeping both **Sublime launchers** as permanent one-click escape hatches next to the in-app editor (WP8, 2026-06-20). Related: [[new-surface-must-earn-its-place-against-existing-ones]] (that prior governs whether a new in-app surface earns its slot; this one governs the build-vs-hand-off choice once an edge case shows up).

---

## needs-you-outranks-busy

**Axis:** ambient-attention design (state precedence when two states are true at once)

**Lean:** When a workspace is in a state that asks the operator to act (a verify-human pause, a permission prompt) and **also** has background work outstanding, the status signal shows the **asking** state. "Something is running" must never hide "you're needed."

**Decision rule:** ask **"is anything asking for the operator right now?"**
- **Yes** → show the needs-you state (blue AwaitingInput), whatever background work is also outstanding.
- **No** → background work may show (purple BackgroundWork); otherwise idle.
- A new "asking" state (a future notification type, a new pause) inherits this precedence by default. A new "busy" state never outranks an ask.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-10-20, why not yet sharpened; directional + overridable):** The dot exists to answer one glance-question: *does this workspace need me?* A dev server kept running **for** the operator's check is exactly where both states are true, and the old mapping picked the one that hid the ask. The costs are asymmetric: a missed "needs you" stalls a workspace (and, in autopilot, misses the one deliberate stop), while a missed "busy" costs nothing.

**Origin:** M16.5 WP1 verify-human (2026-10-20). The probe measured that 37 of 106 verify-human pauses read purple because a background shell was alive. The operator ruled that **every** verify-human pause should read blue, with or without background work (the other ~69 read grey `idle`), which is the precedence this prior generalizes. Related: [[semantic-distance-not-just-visual-distance-for-status-colour]] governs how opposed states must **look**; this prior governs which state **wins** when both hold. [[reuse-the-established-status-palette-before-inventing-a-hue]] supplies the colour (blue = needs you).

## supervisor-chains-execution-workflows-only

**Axis:** automation scope (which workflows the supervisor may advance without the operator)

**Lean:** The supervisor auto-chains only the **execution** workflows (feature, task, and the session-boundary chain). The **product** and **incident** workflows stay human-paced, even in autopilot, and even on an edge the pause-policy table marks AUTO.

**Decision rule:** ask **"is the next step strategy or damage control, rather than executing an agreed plan?"**
- **Yes** (product: vision / roadmap / research / arch / WBS; incident: triage → resolve) → never fire; the operator advances it.
- **No** (feature / task phases, the session-boundary handoff chain) → the policy table decides as today.
- A new workflow is human-paced by default until the operator says otherwise.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-10-21, why not yet sharpened; directional + overridable):** Product steps are strategic decisions, where each output is the input the operator wants to weigh before the next step. Incidents are high-stakes, so an unattended chain into `incident-resolve` closes something the operator has not checked. In both, a wrong fire costs far more than a nudge, which is the asymmetry R-6 already biases the adjudicator toward.

**Origin:** M16.5 WP2 Phase 2 verify-human (2026-10-21). The operator's sample review labelled R040 (I18 → `incident-resolve`) and R133 (P3 → `product-research`) AWAITING. Neither turn's text asked anything; the operator's reasons were "incident workflow shouldn't auto chain" and "product workflow shouldn't auto chain either". The shipped policy table fires both: 31 of 361 mined fire candidates are product (24) or incident (7). The fix is `SURFACE-2026-10-21-SUPERVISOR-AUTO-CHAINS-PRODUCT-AND-INCIDENT-WORKFLOWS` → WBS WP3 task 3.4. Related: [[explicit-selectable-mode-over-inferred-mode]] (the drive mode is still the operator's switch; this prior bounds what any mode may automate).

## simple-version-first-when-the-source-fix-shrank-the-problem

**Axis:** effort vs marginal gain (how far to harden a safety net)

**Lean:** When the underlying problem has already become rare at its source, keep the remaining work on the component that catches it, but build the **simple** version. An advanced enhancement whose likely gain is minor goes to the **backlog** with its measurement, not into the work package. This is not a cut or a deferral of the work itself.

**Decision rule:** ask **"does this fix a failure the operator can see, or tune accuracy on an event that is already rare?"**
- **Visible failure** (it goes silent, does the wrong thing, or a signal is missing) → build it, in its simplest correct form.
- **Accuracy tuning on a rare event** (richer adjudicator input, a cleverer heuristic, chasing the last few points of a score) → backlog it, at low priority, with the measurement that motivated it.
- Do not overcomplicate the simple version to pre-empt the advanced one.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-10-27, why not yet sharpened; directional + overridable):** Since Opus 5.5 and the recent mccc changes, auto-chain breaks are rare at the source. That makes the supervisor a backstop, not the main defence. Every added layer of sophistication costs verification and maintenance permanently, while its payoff shrinks as the event it targets gets rarer.

**Origin:** M16.5 WP3 close (2026-10-27). Task 3.5 re-measured the adjudicator question and kept it: every rewrite traded breaks for waits about one-for-one, and the next lever (more input than the turn's tail) is an advanced, minor-gain enhancement. The operator: *"not to cut or defer, but just make it simple. doesn't have to overcomplicate it. And more advanced enhancement (which likely will produce minor gains) can be sent back to backlog."* Applied at once: `SURFACE-2026-10-21-ADJUDICATOR-FAILS-THE-BREAK-AXIS-ON-ASK-SHAPED-TURNS` was lowered from high to low. WP3's review MAJOR (count the failure alarm machine-wide) stays in WP8, because it is a visible-failure fix. Related: [[supervisor-chains-execution-workflows-only]] (what the supervisor may automate), [[escape-hatch-to-the-os-over-in-app-infrastructure]] (the same "permanent surface for a rare case" cost, on the build-vs-delegate axis).

## chooser-leads-with-what-you-can-act-on

**Axis:** information architecture (ordering inside a list the operator picks from)

**Lean:** A list the operator chooses from leads with the items they can **act on now**. Items whose state the operator already has in front of them (already open, already running) go **last**, grouped and marked, not hidden: they stay reachable, but they never sit where the next action is.

**Decision rule:** for each row ask **"would choosing this start something new, or only show me something I already have?"**
- **Starts something new** → leads, ordered by what the operator was most recently working on (for the picker: last closed).
- **Already in front of me** → a muted, labelled group at the end; clicking it still does the sensible thing (switch to it).
- Do not hide the second group to "clean up" the list; a marked row costs little, a missing one costs a hunt.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-02, why not yet sharpened; directional + overridable):** Attention is the scarce resource (`claudesk-philosophy`). Rows the operator can already see elsewhere (the filmstrip shows every open workspace) are noise in a chooser, and putting them first is the worst place for noise, because the top of a list is where the eye lands for the next action.

**Origin:** M16.5 WP5 task 5.7, Phase 1 verify-human (2026-11-02). The picker sorted by last opened, so the workspaces opened that morning sat at the top of ⌘⇧N. The operator: *"I don't want to see them at the top. That's useless information,"* and ruled the order to be **last closed**, with open workspaces given their own treatment. Related: [[group-surfaces-by-the-question-they-answer]] (ordering of sibling SURFACES; this prior orders ROWS inside one surface), [[needs-you-outranks-busy]] (the same "lead with what needs the operator" instinct, on the status-dot axis).

## a-workspace-is-its-cc-session

**Axis:** product identity (what a workspace must carry vs. what attaches per kind)

**Lean:** A workspace's irreducible core is its **CC session and its status**. Everything else (the IDE right half, time analytics, the supervisor) **attaches per workspace kind** where it can function and is **hidden** where it can't. A new kind of context (a profile, a non-coding directory, a remote host) is accepted once its *session* can be made first-class; it does **not** have to reach IDE parity first.

**Decision rule:** for a proposed workspace kind, ask **"is the CC session, and its status on every surface, first-class here?"**
- **Yes** → the kind is in. Each other surface is in only where it works for that kind, and absent (never greyed out, never erroring) where it doesn't. That is vision Core Principle 7.
- **No** → fix the session path first. IDE surfaces never make up for a second-class session.
- Don't hold a kind back waiting for the IDE half to work there.

**Amendment 2026-12-01 (basic-tier agents):** for a Claude Code workspace the rule above is unchanged. For a workspace running a **basic-tier agent CLI** (first: `agy`), the bar is *"is the session first-class here?"* Status comes **only from the CLI's official signal**. A **partial** state set is acceptable, and with no signal the dot is absent (never scraped). See [[cc-first-other-agents-basic]].

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-14, why not yet sharpened; directional + overridable):** Attention across parallel CC sessions is the scarce resource (`claudesk-philosophy`). Requiring IDE parity before admitting a new context would push useful contexts (profiles, media, remote hosts) back outside Claudesk, where every setup and status tax returns.

**Origin:** the `/product-vision` revisit, 2026-11-14 (roadmap Next item 3). The operator ruled "non-coding workspaces" a product direction ("CC cockpit") and remote workspaces a general capability built against one host first. That was prompted by the `tank-sim-lite-demo` request, whose parity table keeps the session surfaces IN and the IDE surfaces OUT. Related: [[gate-substrate-dependent-feature-class-behind-default-off-opt-in]] (the same no-dead-affordances rule, applied to the workflow gate; this prior applies it to workspace kinds), [[new-surface-must-earn-its-place-against-existing-ones]].

## a-session-behaves-the-same-wherever-it-runs

**Axis:** cross-kind consistency vs. implementation simplicity (how a surface a workspace kind *does* get behaves)

**Lean:** When a non-local workspace kind **can** reproduce a local pane's behaviour (scrollback, TUI mode, keys, injection, close), **match the local behaviour**, even when a simpler non-local behaviour exists, and pay the extra implementation cost.

**Decision rule:** for a surface that is present on a non-local kind, ask **"does it behave the way the same surface does on a local workspace?"**
- **Yes, or reproducible at bounded cost** → match local. Put the cost into the implementation (a guarded invariant, an extra exec), not into a behaviour the operator has to remember.
- **Not reproducible at all** → the surface differs, and that difference is stated where the operator meets it, never discovered.
- This prior does **not** decide *whether* a kind gets a surface. That is [[a-workspace-is-its-cc-session]].

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-14, why not yet sharpened; directional + overridable):** The operator moves between parallel sessions all day. If a pane behaves differently depending on where its CC runs, they must recall which kind of workspace they are in before they can act. That is a context-switching cost in exactly the place Claudesk exists to remove it (`claudesk-philosophy`: attention is the scarce resource).

**Origin:** M17 WP1 probe, Phase 2 verify-human, 2026-11-14. On a remote host, CC's fullscreen TUI would have removed the tmux copy-mode swallow trap (the agent's recommendation). The operator chose inline, "match what my local panes do", accepting the cancel-before-inject invariant on every injection and on close (`arch/remote-workspaces.md` §I). Related: [[a-workspace-is-its-cc-session]], [[primary-surface-is-zero-ceremony-not-a-mode]].

## explicit-action-keeps-its-meaning-passive-event-preserves-work

**Axis:** lifecycle semantics (what an action or event does to a running session)

**Lean:** An **explicit action keeps the meaning it already has**, with no new dialog. A **passive event never destroys work**. Only a **genuinely unclear state** gets a dialog.

**Decision rule:** for a new lifecycle event on any workspace kind, classify it first:
- **Explicit** (a click, a chosen command: close ×, ⏸ "Close, resume later", Recycle, quit) → do what the same action does locally, at face value. Don't add a confirmation just because the context is new.
- **Passive** (a network drop, a crash, sleep, a lost link) → preserve the session and the work; reconnect or resume, never end.
- **Unclear** (intent recorded but not executable, such as closing while the link is down; state Claudesk has no record of, such as an unrecorded live session) → ask, once, in plain words.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-14, why not yet sharpened; directional + overridable):** A click carries intent; a passive event doesn't. So the app acts on clicks at face value, never treats an accident as a decision, and asks only when it truly can't tell.

**Origin:** the M17 roadmap grill, 2026-11-14 (lifecycle rulings R-1–R-4, `roadmap.md` → "### Milestone 17"; mapped in `arch/remote-workspaces.md` §E). Proposed at that session's close, approved 2026-11-14. Related: [[a-session-behaves-the-same-wherever-it-runs]] (R-1's "local parity" is that prior applied to close), [[paired-actions-need-paired-affordances]].

## a-silent-non-action-must-not-read-as-done

**Axis:** feedback design (what the operator sees when Claudesk does NOT do something)

**Lean:** When Claudesk does not carry out something the operator would assume happened (a command not injected, typed keys not sent, a hook not installed, a session not reached or not ended), it **says so visibly**, where the operator will meet it, even at the cost of a toast, a strip or a notice line. A non-action never looks the same as success.

**Decision rule:** for any path that can refuse, skip or fail, ask **"if this quietly did nothing, would the operator believe it was done?"**
- **Yes** → surface it in plain words at the place the operator acts or looks (a toast for a refused action, a strip or notice line for a degraded pane). A `console.warn`, an `eprintln!` or an `ok: true` does not count.
- **No** (the operator would plainly see it didn't happen, or nothing depends on it) → no notice needed.
- This prior is about **non-actions**. It does not ask for confirmations of things that worked: routine success stays quiet.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-16, why not yet sharpened; directional + overridable):** The operator runs parallel sessions and does not re-check what they believe happened. A silent non-action is read as done, the operator moves on, and the miss surfaces much later (a workspace that never got its `/session-restore`, keys typed into nothing) at a far higher cost than the notice would have had (`claudesk-philosophy`: attention is the scarce resource).

**Origin:** four operator calls across M17 WP3–WP4 (2026-11-16): a refused injection shows a toast (WP3 P4; it had been fully silent, a refused `/session-restore` even reported `ok: true`); the dim "reconnecting" notice line rather than a silent freeze (WP3 P5.verify-human.2, option A); the "keys are not sent" strip while the link is down (WP4 AC-7); the remote hook-install warning toast (WP4). Proposed at the WP4 close, approved 2026-11-16. ⚠️ **Known open instance:** since the 2026-11-16 quit-freeze task, a close with the link down ends nothing on the remote, and nothing says so. That is the "unclear → ask, once" case of [[explicit-action-keeps-its-meaning-passive-event-preserves-work]], owned by WP5's R-4 dialogs. Related: [[a-session-behaves-the-same-wherever-it-runs]] (its "stated where the operator meets it, never discovered" clause is this prior applied to a missing surface), [[needs-you-outranks-busy]].

## a-display-prediction-may-be-stale-when-the-click-decides

**Axis:** cost of a display surface vs. its freshness (what a label may read to predict an action)

**Lean:** A label that **predicts** what a click will do may come from **cheap, possibly stale local state**, as long as the click **re-decides** from the real state and **says so** when the outcome differs from the label. Don't pay a connection, a network round trip or project-dir I/O just to draw a label.

**Decision rule:** for a label that predicts an action, ask **"does the click re-derive the decision, rather than read the label back?"**
- **Yes** → read the label from whatever is local and cheap (Claudesk's own stores, the last-known record). A stale label is a display miss; the click's toast names what actually happened.
- **No** (the label IS the input to the action) → the label must be fresh, or the action must stop reading it. Fix the action first.
- This prior covers **predictions** only. A state the operator acts on directly (a status dot, a confirmation's content) is not a prediction.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-16, why not yet sharpened; directional + overridable):** labels are glanced at constantly, while the click is rare and already pays for the real check. Making every glance pay that check (a picker that opens an ssh link to label one row) costs attention and resources on every open for a slightly fresher guess (`claudesk-philosophy`). The M12 auto-resume announcement set the precedent: *"the announcement is a prediction, never the input to the action"*.

**Origin:** M17 WP5 spec, 2026-11-16. Asked when a remote picker row should say "Reconnect" vs. "resume" (knowing needs a connection), the operator ruled: *"Just assume it by a locally stored state from last time it was disconnected knowing that the state might be outdated."* Related: [[a-silent-non-action-must-not-read-as-done]] (the click's toast when the label was stale is that prior applied), [[chooser-leads-with-what-you-can-act-on]].

## background-work-only-for-what-is-on-screen

**Axis:** freshness of a hidden view vs. the cost of keeping it fresh (when live-refresh work runs)

**Lean:** A surface's live-refresh work (polling, re-reading, re-listing) runs **only while that surface is actually in front of the operator**: its workspace is centre stage AND the surface is the active tab. It **catches up when the operator returns** (one immediate refresh against the last known state), rather than keeping a hidden or background view fresh.

**Decision rule:** before giving a view a background refresh loop, ask **"does anyone see the result while it is hidden?"**
- **No** → pause the work while hidden; keep the last known state; refresh once, immediately, on return (and tell the operator it happened, see the corollary).
- **Yes** (a status surface the operator glances at from elsewhere: the filmstrip dots, the menu bar, the PiP) → this prior does not apply; those surfaces ARE on screen.
- A **correctness** dependency on the signal (Recycle's `.session.md` marker) must not ride the paused loop: give it its own on-demand read.

**Corollary (operator, same session):** the first refresh after a return is announced. A small toast says the check started, then gives its result (what changed, or that it failed). Only that first catch-up is announced; the steady refreshes after it are silent.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-11-17, why not yet sharpened; directional + overridable):** freshness only has value at the moment you look. Work done for a view nobody is watching costs something real (a remote exec every few seconds, an ssh session out of the host's `MaxSessions` budget, battery) and buys nothing that a catch-up on return does not. Consistent with `claudesk-philosophy` (attention and resources are spent where the operator is).

**Origin:** M17 WP7 Phase 3 verify-human (2026-11-17). The spec had assumed the remote docs poller runs whenever a remote workspace is open (so a hidden Docs panel stays current and Recycle gets its signal). The operator rejected it: *"no need to poll unless the workspace and the particular Docs tab is active"*, then added the announced catch-up: *"a small toast indicating that an immediate poll has initiated and come back with the result too whether it's successful or failed. only the very first update after switching needs this"*. Related: [[a-display-prediction-may-be-stale-when-the-click-decides]] (the same "don't pay for freshness nobody is reading" thesis, applied to labels), [[a-silent-non-action-must-not-read-as-done]] (why the catch-up announces its failure too).

## cc-first-other-agents-basic

**Axis:** product identity (how far a non-Claude agent CLI is supported)

**Lean:** Claude Code is the **first-class** agent. Another agent CLI (first: Google's Antigravity `agy`) is admitted at a **basic tier**:
- **the core shell:** the picker row, a <10s open, a PTY terminal in the project directory, the workspace lifecycle, and a filmstrip thumbnail;
- **the IDE half and the Sublime buttons**, which depend on the working tree, not the agent;
- **status only from an official signal**: a **partial** state set is fine; with no signal the dot is **absent**.

A basic-tier agent gets **good-enough** versions of what is in scope, not parity.

**No CC feature is generalized for it:** not the hooks, the workflow layer, drive mode, `.session.md` resume or the model override.

**Decision rule:** for a feature proposed for a non-CC agent, ask **"is this part of the core shell, or does it only work because of something CC-specific?"**
- **Core shell, or bound to the working tree** → in.
- **Needs CC's machinery or a CC-shaped substitute** → out for the basic tier. Making it agent-neutral is a vision-level change, not a feature-level one.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-12-01, why not yet sharpened; directional + overridable):** the scarce resource is attention across parallel sessions (`claudesk-philosophy`), so getting a second agent *into the same window* is the win. Generalizing CC's machinery would cost far more than it returns for an agent used less.

**Why (operator-stated, 2026-12-01 grilling, on whether a dot missing "awaiting input" should ship):** *"partial dot is acceptable in this case. it's better than nothing for something that I don't use that often."* The gap with the inferred why: the operator's why is about **usage frequency setting the quality bar** (rarely used → "better than nothing" wins), not only about the cost of generalizing. It argues for partial versions of in-scope surfaces, where the inferred why argued only for keeping things out of scope.

**Origin:** the `/product-vision` revisit, 2026-12-01. The operator asked for `agy` support in the left panel: *"no need for the workflow system feature, nor many features primarily targeting claude code. just basics."* They then picked "CC-first, others basic" over "agy as a single exception" and "agent-agnostic", and "research hooks; else no dot" for status. Amends: [[a-workspace-is-its-cc-session]]. Related: [[set-a-spawn-time-choice-where-the-spawn-is-chosen]] (the agent is a picker-row setting), [[gate-substrate-dependent-feature-class-behind-default-off-opt-in]].

## a-choice-that-decides-relevance-leads-and-resets-its-dependents

**Axis:** information architecture + dependency between settings (ordering, and what a change does to the settings below it)

**Lean:** When one setting decides whether other settings apply at all, it is the **root**: it comes **first** in the stack, and changing it **resets** the settings it makes irrelevant. A root choice is **never blocked** by a dependent one.

**Decision rule:** for two settings on the same surface, ask **"does the value of A decide whether B exists or means anything?"**
- **Yes** → A comes first; picking an A value that makes B irrelevant clears B (in the same write), and the UI does not disable A's options because of B.
- **No** (independent settings) → order by the usual reading order; neither resets the other.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-12-02, why not yet sharpened; directional + overridable):** the root choice is the question answered first. A dependent setting holding the root hostage inverts that, and "disabled because of something below it" reads as the UI fighting you.

**Why (operator-stated, 2026-12-02):** *"it determines if the other 3 are relevant or not in the first place"* (the order) and *"the agent pick will determine the profile being offered … switching to agy means the whole profile option would be gone"* (the reset).

**Origin:** M19 WP4 Phase 2 verify-human (2026-12-02). The picker cell shipped the agent line LAST, with `agy` disabled on a non-default-profile row ("needs the default profile"). The operator moved the agent line first and replaced the disabled option with a profile reset on the switch. Related: [[set-a-spawn-time-choice-where-the-spawn-is-chosen]] (all four lines are spawn-time choices on the picker row), [[cc-first-other-agents-basic]] (the agent is what decides which CC-only settings exist), [[explicit-selectable-mode-over-inferred-mode]].

## confirm-before-an-irreversible-loss

**Axis:** destructive-action safety (when a click needs a confirmation)

**Lean:** An action that **deletes or resets something the user cannot easily get back** always asks first. The prompt names **exactly what will be lost**, and the safe choice (Cancel) is the default. An action that loses nothing does **not** ask: no confirmation for its own sake.

**Decision rule:** before an action writes, ask **"after this, is anything gone that the user could not restore with one obvious step?"**
- **Yes** (a setting reset, a pending resume dropped, a file deleted) → confirm, naming each loss in plain words; Cancel is focused and is what Esc means; Cancel changes nothing.
- **No** (the value is kept, only hidden; or the action is trivially reversible) → act at once.
- Compute the losses for THIS action and THIS row; never a blanket "are you sure?".

**Why (operator-stated, 2026-12-02):** *"if an action is going to delete something and can't be easily undone, a confirmation is needed always"* — raised as *"to prevent user accidentally picking agy and end up dropping / lossing settings and project state"*.

**Boundary with [[explicit-action-keeps-its-meaning-passive-event-preserves-work]] (complementary, operator-approved 2026-12-02):** that prior forbids a confirmation added *just because the context is new*; this one requires one *whenever the action destroys something irreversible*. Together: no ceremony for its own sake, and always a guard on an irreversible loss.

**Origin:** M19 WP4 Phase 2 verify-human (2026-12-02). After the agent switch was made to reset a non-default profile and clear the row's pending `↻ continue`, the operator asked for a confirmation. Built as `agentSwitchLosses` / `agentSwitchSpec` (`src/components/picker/agentLine.ts`). Related: [[a-choice-that-decides-relevance-leads-and-resets-its-dependents]] (the reset this guards), [[paired-actions-need-paired-affordances]].


## guard-the-trust-boundary-not-each-action

**Axis:** security vs. friction on a control surface the operator trusts

**Lean:** When a device or channel is the operator's own, put the protection at the **boundary**: who may connect (pairing, pinned keys), whether it is on (off by default, no surface bound), and whether it is visible and revocable (a connected indicator, one-click revoke). Do **not** add per-action confirms, command allow-lists, or context refusals (locked screen, app in the background).

**Decision rule:** ask **"is the actor already authenticated as the operator?"**
- **Yes** → it acts with the operator's full reach; the effort goes into the boundary and into making the connection visible.
- **No** → it never gets in at all. A half-trusted actor with a filtered command set is not a state we design for.

**Why (⚠️ INFERRED; approved as proposed by the operator 2026-12-18, why not yet sharpened; directional + overridable):** The use case is away-from-desk control. Every per-action gate breaks exactly the moment the surface exists for, so it costs the operator constantly while stopping nothing the pinned boundary did not already stop.

**Boundary with [[confirm-before-an-irreversible-loss]] (complementary):** this prior forbids gating the trusted actor's *actions*; that one still governs the operator's own destructive controls around the boundary. Unpair deletes the pins (a re-pair needs the QR again), so Unpair confirms; pairing a phone and turning the link on lose nothing, so they don't.

**Origin:** M21 `/util-grill-me` (2026-12-18), the companion link: a paired phone counts as the operator's keyboard (full input into every workspace incl. remote ones, works while the Mac is locked), protected by pinned mutual TLS, default-off with no socket bound, a connected indicator, one-click Unpair, and a Keychain-held key. Related: [[gate-substrate-dependent-feature-class-behind-default-off-opt-in]] (the default-off half), [[escape-hatch-to-the-os-over-in-app-infrastructure]] (its listener tie-breaker was ruled not to apply: phone control is an everyday path, not an edge case).


## a-one-off-action-leaves-nothing-to-clean-up

**Axis:** defaults-vs-config (how long the state an action creates should live)

**Lean:** When the operator's need is **temporary** (this session, this network, this once), offer a form of the action that **expires on its own**, instead of making them save something now and remove it later. A permanent form stays available beside it (one click to keep it); the temporary form is not a hidden mode, it is a second, named action.

**Decision rule:** ask **"will the reason for this action still exist after this session, network or task ends?"**
- **No, or often no** → offer the self-expiring form, and end it at the event that makes it moot (leaving the network, link off, restart), never on a timer the operator must think about.
- **Yes** → the saved form, with its paired undo ([[paired-actions-need-paired-affordances]]).

**Why (⚠️ INFERRED; accepted as written by the operator 2026-12-21; directional + overridable):** Saved state outlives the reason it was created. Leftovers pile up (one dead hotspot row per hotspot start) and cost attention later, on top of the action itself: a cleanup chore that exists only because the tool could not tell "for now" from "for good".

**Boundary with [[confirm-before-an-irreversible-loss]] (complementary):** a self-expiring action loses nothing when it ends (nothing was saved), so its end needs no confirmation.

**Origin:** M21 WP5 verify-human (2026-12-21). The operator's Pixel 8a hotspot gets a new gateway MAC on every start, so a trusted hotspot showed up as a new, untrusted network each time and left a dead saved row behind. The operator asked for *"a way to just trust a network temporarily without having to forget it afterward"* → **Trust until I leave** (trusted for now, nothing stored, ended when the Mac leaves the network, the link turns off, or Claudesk restarts; **Keep** or a name saves it). Related: [[confirm-before-an-irreversible-loss]], [[paired-actions-need-paired-affordances]].


## away-from-the-mac-means-the-phone-alone

**Axis:** completeness of a remote flow (what may be left for the operator to do at the Mac)

**Lean:** Every away-from-the-Mac flow works from the phone alone, the first time too: no setup at the Mac beforehand, and no failure whose fix is at the Mac when the phone could do it.

**Decision rule:** for each step and each failure of a phone flow, ask **"what does the operator do now, with only the phone?"**
- **"Go to the Mac"**, and the phone could do it → the flow is not finished: derive the setting instead of asking for it, or bring the question to the phone.
- **"Go to the Mac"**, and the phone truly cannot → say so in plain words, at once; never a silent wait.

**Why (operator-stated, 2026-12-26):** *"When I'm away, how can I do anything on the Mac?"* A phone flow with one step at the Mac fails exactly when it is needed.

**Boundary with [[guard-the-trust-boundary-not-each-action]] (complementary):** that prior says a paired phone MAY do everything; this one says the flow must LET it. Neither licenses answering for the operator: a question that is theirs (trusting an existing folder, the Bypass Permissions warning) is asked on the phone, not skipped.

**Origin:** `companion-projects` spec (2026-12-26). An early draft broke it twice, with a projects-folder setting on the Mac and trust settled at the Mac; both were replaced (places derived from the listed projects; `answer_trust` / `answer_bypass`). Approved as proposed by the operator the same day.
