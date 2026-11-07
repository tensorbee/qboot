import { useUi } from "../store/ui";
import { isThemeSetting } from "../store/ui";

/** Uses the same saved appearance preference as Settings and the shortcut. */
export function ThemeSwitcher() {
  const setting = useUi((s) => s.themeSetting);
  const saving = useUi((s) => s.themeSaving);
  const choose = useUi((s) => s.chooseTheme);
  return (
    <label className="theme-switcher">
      <span className="visually-hidden">Theme</span>
      <select
        className="select"
        value={setting}
        disabled={saving}
        aria-busy={saving || undefined}
        onChange={(e) => {
          if (isThemeSetting(e.target.value)) choose(e.target.value);
        }}
      >
        <option value="tensorbee-dark">Dark</option>
        <option value="tensorbee-light">Light</option>
        <option value="high-contrast">High contrast</option>
        <option value="system">System</option>
      </select>
    </label>
  );
}
