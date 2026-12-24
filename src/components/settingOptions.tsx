// The <option> lists that more than one <select> shows, so labels and order cannot drift between
// the picker row, the workspace header and the new-project sheet. Each caller keeps its own
// <select>; a caller with extra options (the row's "missing" / "New profile…") adds them after.

import { DRIVE_MODES, DRIVE_MODE_UNSET_PLACEHOLDER } from "../cc/driveMode";
import { DEFAULT_PROFILE_LABEL } from "./picker/profileLine";

/** Unset (`""`), then every drive mode. */
export function DriveModeOptions() {
  return (
    <>
      <option value="">{DRIVE_MODE_UNSET_PLACEHOLDER}</option>
      {DRIVE_MODES.map((m) => (
        <option key={m} value={m}>
          {m}
        </option>
      ))}
    </>
  );
}

/** The default profile (`""`), then the listed ones. */
export function ProfileOptions({ names }: { names: readonly string[] }) {
  return (
    <>
      <option value="">{DEFAULT_PROFILE_LABEL}</option>
      {names.map((n) => (
        <option key={n} value={n}>
          {n}
        </option>
      ))}
    </>
  );
}
