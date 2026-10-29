import { useEffect, useState } from "react";

import { Logo } from "../brand/Logo";

/** Shown only while the engine loads; fades in after 150 ms (spec/09 §4.3). */
export function LaunchScreen() {
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setVisible(true), 150);
    return () => clearTimeout(t);
  }, []);
  return (
    <div className={`launch${visible ? " launch-visible" : ""}`} aria-busy="true">
      <Logo variant="logo" height={40} />
      <div className="launch-name">qboot</div>
      <p className="muted">design-first bootstrapping for local models</p>
    </div>
  );
}
