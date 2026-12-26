// The slash command behind each of the phone's workflow commands. `session_restore` and
// `session_start` are the skill row's own buttons, read from its list so there is one definition;
// `product_vision` has no button on the Mac (like `remote_session`): it is how an idea that came
// up away from the desk gets recorded.

import { RESTORE_COMMAND } from "../components/workspace/recycleSession";
import { SKILL_BUTTONS } from "../components/workspace/skillButtons";

/** The row's first button is `/session-start` (pinned by `linkBridgeWiring.test.tsx`). */
const [START] = SKILL_BUTTONS;

export const PHONE_SKILLS = {
  session_restore: RESTORE_COMMAND,
  product_vision: "/product-vision",
  session_start: START.command,
} as const;
