export interface FaqItem {
  question: string;
  answer: string;
  link?: { label: string; href: string };
}

/** Asked on the home page and again where people download. */
export const smartScreenFaq: FaqItem = {
  question: "Why does Windows SmartScreen show a warning on the installer?",
  answer:
    "Windows SmartScreen warns on newly released open-source executables until a production code-signing certificate builds reputation. Muelle is built publicly on GitHub Actions from MIT source code and is integrating SignPath Foundation code signing; click More info → Run anyway, or build directly from source.",
  link: { label: "Read the code signing policy", href: "/code-signing-policy" },
};

export const homeFaqs: FaqItem[] = [
  {
    question: "What is Muelle?",
    answer:
      "Muelle is a free, MIT open-source macOS dock for Windows 11 and Windows 10 written in native Rust and Win32. It replaces the Windows taskbar with a translucent glass dock featuring hover magnification, Genie minimize animations, an optional top menu bar, Dynamic Island media controls, Spotlight-style search (Win+S, replacing Windows Search while Spotlight is active), and AI quota indicators.",
    link: { label: "Explore all features", href: "/features" },
  },
  {
    question: "How does Muelle compare to MyDockFinder, Winstep Nexus, and RocketDock?",
    answer:
      "Unlike MyDockFinder (paid closed-source on Steam), Winstep Nexus (freemium closed-source), or RocketDock (discontinued since 2008), Muelle is 100% free, MIT open source, and actively built in Rust for modern Windows 11 and 10. It uses roughly 3.1 MB of memory and 0% CPU at idle, requires no admin rights, and includes a top menu bar and Spotlight-style search built in.",
    link: { label: "Read the full comparison", href: "/compare" },
  },
  {
    question: "Does Muelle slow down Windows or affect gaming FPS?",
    answer:
      "No. Muelle is a native Win32 and DirectComposition executable rather than an Electron app, using about 3.1 MB of RAM and 0% CPU while idle with no background polling timers. When you open a fullscreen game or video, Muelle automatically hides itself so it never interferes with frame rate or input.",
  },
  {
    question: "Is Muelle safe and reversible? What happens to my Windows taskbar?",
    answer:
      "Muelle is completely reversible and never patches Windows system files or registry shell keys. It hides the native Windows taskbar while running and restores it immediately when you quit or uninstall. A tiny guardian process also watches the dock and automatically brings the taskbar back if the dock ever stops.",
  },
  {
    question: "Does Muelle support Windows 10, Windows 11, and multiple monitors?",
    answer:
      "Yes. Muelle supports 64-bit Windows 10 (version 1903 or later) and Windows 11 across single and multi-monitor setups. You can place the dock on your primary display, a specific monitor, follow your active display, or mirror it across all screens, and filter open apps per display.",
  },
  {
    question: "How do I make Windows 11 look like a Mac?",
    answer:
      "Install Muelle for the parts you use all day: a Mac-style Dock in place of the Windows taskbar, the top menu bar, Spotlight-style search, Launchpad, the Genie effect and Mac-style icons. Then set Windows to dark or light mode with transparency. It takes about ten minutes, costs nothing and changes no system files.",
    link: { label: "Follow the step-by-step guide", href: "/make-windows-11-look-like-mac" },
  },
  {
    question: "What macOS features are included besides the Dock?",
    answer:
      "Beyond the glass Dock and Genie minimize effect, Muelle includes an optional macOS-style top menu bar, a Dynamic Island with music playback controls and a real-time audio visualizer, Spotlight-style search via Win+S (replacing Windows Search while Spotlight is active), pinned folder stacks, Liquid Glass themes, live Dock cards for weather, music, AI usage, system status and files, and AI usage tracking for Claude Code, Codex, Gemini CLI, OpenCode Go, and Antigravity.",
    link: { label: "See the complete feature list", href: "/features" },
  },
  smartScreenFaq,
  {
    question: "Does Muelle collect telemetry or send personal data?",
    answer:
      "No. Muelle has no user accounts, analytics, or telemetry servers. Optional network features such as GitHub update checks, Open-Meteo weather forecasts, wallpaper downloads, and direct AI provider quota checks go straight from your PC to each service and can be turned off in Settings.",
    link: { label: "Read the privacy policy", href: "/privacy" },
  },
];

export function buildFaqSchema(items: readonly FaqItem[], pageUrl: string): Record<string, unknown> {
  return {
    "@type": "FAQPage",
    "@id": `${pageUrl}#faq`,
    mainEntity: items.map((item) => ({
      "@type": "Question",
      name: item.question,
      acceptedAnswer: {
        "@type": "Answer",
        text: item.answer,
      },
    })),
  };
}
