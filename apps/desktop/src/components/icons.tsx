import type { ReactNode } from "react";
import type { ScreenId } from "../lib/screens";

function Svg({ children, size = 18 }: { children: ReactNode; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export const SCREEN_ICONS: Record<ScreenId, ReactNode> = {
  home: (
    <Svg>
      <rect x="3.5" y="4" width="17" height="12" rx="2.5" />
      <path d="M8 20h8M12 16v4" />
      <path d="M7.5 9.5h5M7.5 12.5h3" />
    </Svg>
  ),
  tasks: (
    <Svg>
      <rect x="4" y="4" width="16" height="4" rx="1.5" />
      <rect x="4" y="10" width="16" height="4" rx="1.5" />
      <rect x="4" y="16" width="10" height="4" rx="1.5" />
    </Svg>
  ),
  history: (
    <Svg>
      <path d="M4 12a8 8 0 1 0 2.3-5.6" />
      <path d="M4 5v4h4" />
      <path d="M12 8v4.5l3 2" />
    </Svg>
  ),
  settings: (
    <Svg>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M6 6l1.4 1.4M16.6 16.6 18 18M18 6l-1.4 1.4M7.4 16.6 6 18" />
    </Svg>
  ),
  onboarding: (
    <Svg>
      <path d="M12 3.5 5 6.2v5.1c0 4.2 2.8 7.7 7 9.2 4.2-1.5 7-5 7-9.2V6.2L12 3.5Z" />
      <path d="m9 12 2 2 4-4" />
    </Svg>
  ),
  point: (
    <Svg>
      <circle cx="12" cy="12" r="7.5" />
      <circle cx="12" cy="12" r="2.2" />
      <path d="M12 2.5v4M12 17.5v4M2.5 12h4M17.5 12h4" />
    </Svg>
  ),
  about: (
    <Svg>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 11v5.5M12 7.6v.2" />
    </Svg>
  ),
};

export function RefreshIcon() {
  return (
    <Svg size={15}>
      <path d="M20 11a8 8 0 0 0-14.7-4M4 4v4h4" />
      <path d="M4 13a8 8 0 0 0 14.7 4M20 20v-4h-4" />
    </Svg>
  );
}

export function LockIcon() {
  return (
    <Svg size={13}>
      <rect x="5" y="10" width="14" height="10" rx="2" />
      <path d="M8.5 10V7.5a3.5 3.5 0 0 1 7 0V10" />
    </Svg>
  );
}
