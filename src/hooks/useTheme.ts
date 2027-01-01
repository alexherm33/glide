import { useEffect } from "react";
import { useApp } from "../stores/app";

/** Follows Windows live when the theme is set to "system". */
export function useTheme(): void {
  const theme = useApp((s) => s.data?.settings.theme ?? "system");
  useEffect(() => {
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = theme === "system" ? (dark.matches ? "dark" : "light") : theme;
      document.documentElement.dataset.theme = resolved;
    };
    apply();
    dark.addEventListener("change", apply);
    return () => dark.removeEventListener("change", apply);
  }, [theme]);
}
