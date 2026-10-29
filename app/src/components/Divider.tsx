import { useRef } from "react";

/**
 * Draggable 1 px divider with a 4 px hit area (spec/09 §3.3). `side` is the pane
 * the divider belongs to; dragging reports the new width, double-click resets.
 */
export function Divider({
  label,
  side,
  width,
  onResize,
  onCommit,
  onReset,
}: {
  label: string;
  side: "left" | "right";
  width: number;
  onResize: (width: number) => void;
  onCommit: () => void;
  onReset: () => void;
}) {
  const start = useRef<{ x: number; width: number } | null>(null);
  return (
    <div
      className={`divider divider-${side}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        start.current = { x: e.clientX, width };
      }}
      onPointerMove={(e) => {
        if (!start.current) return;
        const dx = e.clientX - start.current.x;
        onResize(start.current.width + (side === "left" ? dx : -dx));
      }}
      onPointerUp={() => {
        if (start.current) onCommit();
        start.current = null;
      }}
      onDoubleClick={onReset}
    />
  );
}
