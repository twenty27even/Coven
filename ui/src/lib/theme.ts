import { create } from "zustand";
import { persist } from "zustand/middleware";

export type Theme = "dark" | "light" | "midnight";
export type Accent = "violet" | "blue" | "emerald";

interface ThemeState {
  theme: Theme;
  accent: Accent;
  userName: string;
  setTheme: (t: Theme) => void;
  setAccent: (a: Accent) => void;
  setUserName: (n: string) => void;
}

const ACCENT_COLORS: Record<Accent, string> = {
  violet: "#7c3aed",
  blue: "#3b82f6",
  emerald: "#10b981",
};

export const useTheme = create<ThemeState>()(
  persist(
    (set) => ({
      theme: "dark",
      accent: "violet",
      userName: "",
      setTheme: (theme) => {
        document.documentElement.setAttribute("data-theme", theme);
        if (theme !== "light") document.documentElement.classList.add("dark");
        else document.documentElement.classList.remove("dark");
        set({ theme });
      },
      setAccent: (accent) => {
        document.documentElement.style.setProperty("--color-primary", ACCENT_COLORS[accent]);
        set({ accent });
      },
      setUserName: (userName) => set({ userName }),
    }),
    { name: "coven-theme" }
  )
);

export function initTheme() {
  const state = useTheme.getState();
  state.setTheme(state.theme);
  state.setAccent(state.accent);
}