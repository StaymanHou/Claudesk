// M21 WP3 — the companion link's indicator at the filmstrip's trailing end (arch §G).
//
// Present ONLY while the link is on (Core Principle 7: no dead affordance): dim while no phone
// is connected, lit while one is. A click opens the Phone sheet.

/** What the indicator shows for a link state. `null` state (not answered yet) = absent. */
export type PhoneIndicatorState = "absent" | "waiting" | "connected";

export function phoneIndicatorState(
  link: { enabled: boolean; connected: boolean } | null | undefined,
): PhoneIndicatorState {
  if (!link || !link.enabled) return "absent";
  return link.connected ? "connected" : "waiting";
}

export function PhoneIndicator({
  link,
  onOpen,
}: {
  link: { enabled: boolean; connected: boolean } | null | undefined;
  onOpen: () => void;
}) {
  const state = phoneIndicatorState(link);
  if (state === "absent") return null;
  const connected = state === "connected";
  const title = connected
    ? "Phone connected (⌘⇧M)"
    : "Phone link on, no phone connected (⌘⇧M)";
  return (
    <button
      type="button"
      className={`filmstrip-phone${connected ? " filmstrip-phone--connected" : ""}`}
      data-testid="phone-indicator"
      data-connected={connected ? "true" : "false"}
      aria-label={title}
      title={title}
      onClick={onOpen}
    >
      <svg
        width="16"
        height="16"
        viewBox="0 0 16 16"
        fill="none"
        aria-hidden="true"
      >
        {/* A phone outline with a speaker slot. */}
        <rect
          x="4.5"
          y="1.5"
          width="7"
          height="13"
          rx="1.5"
          stroke="currentColor"
          strokeWidth="1.3"
        />
        <rect x="7" y="12" width="2" height="1" rx="0.5" fill="currentColor" />
      </svg>
    </button>
  );
}
