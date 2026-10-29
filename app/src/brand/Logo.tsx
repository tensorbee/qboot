// TensorBee logo from assets/brand via `cargo xtask brand` (spec/09 §4).
// The SVGs use currentColor, so the logo takes the theme's text colour.

import logo from "./logo.svg?raw";
import mark from "./mark.svg?raw";

export function Logo({ variant, height }: { variant: "logo" | "mark"; height: number }) {
  return (
    <span
      className="brand-logo"
      role="img"
      aria-label={variant === "logo" ? "qboot by TensorBee" : "TensorBee"}
      style={{ height }}
      // Trusted, build-time asset generated from the user's logo file.
      dangerouslySetInnerHTML={{ __html: variant === "logo" ? logo : mark }}
    />
  );
}
