import claude from "@/assets/usage/claude.svg";
import codex from "@/assets/usage/codex.svg";
import gemini from "@/assets/usage/gemini.svg";
import opencode from "@/assets/usage/opencode.svg";

export interface QuotaExample {
  label: string;
  used: number;
  resets: string;
}

/** One supported AI client with illustrative, not live, quota values. */
export interface UsageProvider {
  name: string;
  logo: ImageMetadata;
  color: string;
  primary: QuotaExample;
  secondary?: QuotaExample;
}

export const usageProviders: UsageProvider[] = [
  {
    name: "Claude Code",
    logo: claude,
    color: "#d97757",
    primary: { label: "5 h", used: 46, resets: "Resets 3:10 PM" },
    secondary: { label: "7 d", used: 35, resets: "Resets Nov 21" },
  },
  {
    name: "Codex",
    logo: codex,
    color: "#87bef5",
    primary: { label: "5 h", used: 28, resets: "Resets 4:30 PM" },
    secondary: { label: "7 d", used: 41, resets: "Resets Nov 21" },
  },
  {
    name: "OpenCode Go",
    logo: opencode,
    color: "#84c4a6",
    primary: { label: "5 h", used: 25, resets: "Resets 4:00 PM" },
    secondary: { label: "7 d", used: 40, resets: "Resets Nov 21" },
  },
  {
    name: "Gemini / Antigravity",
    logo: gemini,
    color: "#6f92ff",
    primary: { label: "Gemini Pro", used: 49, resets: "Resets 5:10 PM" },
    secondary: { label: "Gemini Flash", used: 18, resets: "Resets Nov 21" },
  },
];

export const usageIntro = {
  eyebrow: "AI usage",
  title: "AI plan usage, at a glance.",
  lead: "Claude Code, Codex, OpenCode Go, Gemini, Antigravity and Z.ai, in the menu bar or in the Dock.",
} as const;

export const usageFacts = [
  {
    title: "Only while you use them",
    body: "Each AI appears while its app is open.",
  },
  {
    title: "Your existing session",
    body: "It uses the sign-in already on your PC and stores no credentials.",
  },
  {
    title: "Straight to the provider",
    body: "Limits refresh every five minutes, or when you ask.",
  },
  {
    title: "One switch to turn it off",
    body: "Turn it off in Settings whenever you like.",
  },
] as const;
