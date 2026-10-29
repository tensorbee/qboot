import * as RadixDialog from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { useRef, type ReactNode } from "react";

/** Centred dialog: scrim, focus trapped, esc closes, focus restored (spec/09 §6). */
export function Dialog({
  open,
  onClose,
  title,
  description,
  width = 520,
  className,
  children,
  hideTitle,
  initialFocus,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  width?: number;
  className?: string;
  children: ReactNode;
  hideTitle?: boolean;
  /** Element to focus when the dialog opens (default: first focusable). */
  initialFocus?: React.RefObject<HTMLElement | null>;
}) {
  const content = useRef<HTMLDivElement>(null);
  return (
    <RadixDialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <RadixDialog.Portal>
        <RadixDialog.Overlay className="scrim" />
        <RadixDialog.Content
          className={`dialog${className ? ` ${className}` : ""}`}
          style={{ width }}
          onOpenAutoFocus={(e) => {
            // Focus the requested control, else the dialog itself (not the
            // close button, which would show a focus ring on open).
            e.preventDefault();
            const target = initialFocus?.current ?? content.current;
            target?.focus();
          }}
          ref={content}
          tabIndex={-1}
        >
          <header className={hideTitle ? "visually-hidden" : "dialog-header"}>
            <RadixDialog.Title className="dialog-title">{title}</RadixDialog.Title>
            {!hideTitle && (
              <RadixDialog.Close className="icon-button" aria-label="Close">
                <X size={16} />
              </RadixDialog.Close>
            )}
          </header>
          {description ? (
            <RadixDialog.Description className="dialog-description">
              {description}
            </RadixDialog.Description>
          ) : (
            <RadixDialog.Description className="visually-hidden">{title}</RadixDialog.Description>
          )}
          {children}
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  );
}
