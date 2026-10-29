import * as Tabs from "@radix-ui/react-tabs";
import { useEffect, useId, useRef, useState } from "react";

import { Dialog } from "../components/Dialog";
import { Badge, StatusIcon } from "../components/primitives";
import type { PromptStatus, Section, SettingField, SettingValue } from "../ipc/bindings.gen";
import { resetPrompts } from "../lib/interview";
import { errorMessage, ipc } from "../ipc/client";
import { homePath } from "../lib/format";
import { useUi } from "../store/ui";

const SECTIONS: { id: Section; title: string }[] = [
  { id: "model", title: "Model" },
  { id: "appearance", title: "Appearance" },
  { id: "editor", title: "Editor" },
];

const SOURCE_LABEL = { default: "Default", user: "User", project: "Project" } as const;

const asText = (v: SettingValue) => (typeof v === "string" ? v : String(v));

/** Parse a typed draft by the field's kind; `null` means "not a number". */
function parse(field: SettingField, draft: string): SettingValue | null {
  switch (field.kind.type) {
    case "integer":
    case "float": {
      const n = Number(draft.trim());
      return draft.trim() === "" || Number.isNaN(n) ? null : n;
    }
    default:
      return draft;
  }
}

function expected(field: SettingField): string {
  const k = field.kind;
  if (k.type === "integer") return `expected a whole number from ${k.min} to ${k.max}`;
  if (k.type === "float") return `expected a number from ${k.min} to ${k.max}`;
  return "";
}

/** Segmented choices are a radiogroup, which a `<label>` cannot name. */
const isSegmented = (f: SettingField) => f.kind.type === "choice" && f.kind.options.length <= 4;

function FieldControl({
  field,
  draft: pending,
  onDraft,
  controlId,
  labelId,
  errorId,
  hasError,
  onCommit,
}: {
  field: SettingField;
  /** Unsaved text, when the user is editing this field. */
  draft: string | undefined;
  onDraft: (text: string) => void;
  controlId: string;
  labelId: string;
  errorId: string;
  hasError: boolean;
  onCommit: (value: SettingValue | null, draft: string) => void;
}) {
  const draft = pending ?? asText(field.value);
  const kind = field.kind;
  const a11y = {
    id: controlId,
    "aria-describedby": errorId,
    "aria-invalid": hasError || undefined,
  };

  if (kind.type === "bool") {
    const on = field.value === true;
    return (
      <button
        role="switch"
        aria-checked={on}
        className={`switch${on ? " switch-on" : ""}`}
        onClick={() => onCommit(!on, String(!on))}
        {...a11y}
      >
        <span className="switch-label">{on ? "On" : "Off"}</span>
      </button>
    );
  }
  if (kind.type === "choice" && isSegmented(field)) {
    return (
      <div className="segmented" role="radiogroup" aria-labelledby={labelId} {...a11y}>
        {kind.options.map((o) => {
          const checked = asText(field.value) === o.value;
          return (
            <button
              key={o.value}
              role="radio"
              aria-checked={checked}
              className={`segment${checked ? " segment-on" : ""}`}
              onClick={() => !checked && onCommit(o.value, o.value)}
            >
              {o.label}
            </button>
          );
        })}
      </div>
    );
  }
  if (kind.type === "choice") {
    return (
      <select
        className="select"
        value={asText(field.value)}
        onChange={(e) => onCommit(e.target.value, e.target.value)}
        {...a11y}
      >
        {kind.options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    );
  }
  const numeric = kind.type === "integer" || kind.type === "float";
  const commit = () => {
    if (draft !== asText(field.value) || hasError) onCommit(parse(field, draft), draft);
  };
  return (
    <input
      className={`input${numeric ? " input-number" : ""}`}
      value={draft}
      inputMode={numeric ? "decimal" : undefined}
      placeholder={kind.type === "text" ? kind.placeholder : undefined}
      spellCheck={false}
      autoCapitalize="off"
      autoCorrect="off"
      onChange={(e) => onDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
      }}
      {...a11y}
    />
  );
}

function FieldRow({
  field,
  error,
  draft,
  onDraft,
  onCommit,
}: {
  field: SettingField;
  error: string | undefined;
  draft: string | undefined;
  onDraft: (key: string, text: string) => void;
  onCommit: (key: string, value: SettingValue | null, draft: string) => void;
}) {
  const id = useId();
  return (
    <div className={`setting${error ? " setting-invalid" : ""}`}>
      <div className="setting-text">
        <label
          className="setting-label"
          id={`${id}-label`}
          htmlFor={isSegmented(field) ? undefined : `${id}-control`}
        >
          {field.label}
        </label>
        <span className="setting-help muted small">{field.help}</span>
        <span className="setting-file faint small mono" title={field.writesTo}>
          saved in {homePath(field.writesTo).split("/").pop()}
        </span>
      </div>
      <div className="setting-control">
        <FieldControl
          field={field}
          draft={draft}
          onDraft={(t) => onDraft(field.key, t)}
          controlId={`${id}-control`}
          labelId={`${id}-label`}
          errorId={`${id}-error`}
          hasError={error !== undefined}
          onCommit={(v, draft) => onCommit(field.key, v, draft)}
        />
        <span id={`${id}-error`} className="setting-error" role={error ? "alert" : undefined}>
          {error && (
            <>
              <StatusIcon status="failed" size={12} label="" />
              {error}
            </>
          )}
        </span>
      </div>
      <span className="setting-source">
        <Badge tone={field.source === "default" ? "neutral" : "info"}>
          {SOURCE_LABEL[field.source]}
        </Badge>
      </span>
    </div>
  );
}

interface Draft {
  text: string;
  /** The saved value when editing began. */
  base: SettingValue;
}

/** A field changed on disk while it was being edited (spec/01 §5). */
function MergeDialog({
  field,
  draft,
  onKeepMine,
  onTakeTheirs,
}: {
  field: SettingField;
  draft: Draft;
  onKeepMine: () => void;
  onTakeTheirs: () => void;
}) {
  const [diff, setDiff] = useState(false);
  const keep = useRef<HTMLButtonElement>(null);
  return (
    <Dialog
      open
      onClose={onKeepMine}
      title="Changed on disk"
      description={`${field.label} was changed in ${homePath(field.writesTo)} while you were editing it.`}
      width={520}
      initialFocus={keep}
    >
      {diff && (
        <pre className="merge-diff" aria-label="Difference">
          <span className="merge-del">− {asText(field.value)} (on disk)</span>
          {"\n"}
          <span className="merge-add">+ {draft.text} (yours, not saved)</span>
        </pre>
      )}
      <div className="dialog-actions">
        <button className="button button-ghost" onClick={() => setDiff(!diff)} aria-expanded={diff}>
          {diff ? "Hide diff" : "View diff"}
        </button>
        <button className="button" onClick={onTakeTheirs}>
          Take theirs
        </button>
        <button className="button button-primary" onClick={onKeepMine} ref={keep}>
          Keep mine
        </button>
      </div>
    </Dialog>
  );
}

/** The sheet's content: mounted while the sheet is open. */
function SettingsBody() {
  const view = useUi((s) => s.settings);
  const setSettings = useUi((s) => s.setSettings);
  const [section, setSection] = useState<Section | "prompts">("model");
  const prompts = useUi((s) => s.boot?.project?.project.prompts ?? null);
  const readOnly = useUi((s) => s.boot?.readOnly ?? true);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});

  useEffect(() => {
    ipc
      .settingsGet()
      .then(setSettings)
      .catch(() => {});
  }, [setSettings]);

  const fields = view?.fields ?? [];
  const without = <T,>(m: Record<string, T>, key: string) =>
    Object.fromEntries(Object.entries(m).filter(([k]) => k !== key));

  const onDraft = (key: string, text: string) => {
    const field = fields.find((f) => f.key === key);
    if (!field) return;
    setDrafts((d) => ({ ...d, [key]: { text, base: d[key]?.base ?? field.value } }));
  };

  const commit = (key: string, value: SettingValue | null, draft: string) => {
    const field = fields.find((f) => f.key === key);
    if (!field) return;
    // The file changed under this draft: the merge dialog decides, not a blur.
    const pending = drafts[key];
    if (pending && pending.base !== field.value) return;
    if (value === null) {
      setErrors((e) => ({ ...e, [key]: `"${draft}" is not valid: ${expected(field)}` }));
      return;
    }
    if (value === field.value) {
      setErrors((e) => without(e, key));
      setDrafts((d) => without(d, key));
      return;
    }
    ipc
      .settingsSet(key, value)
      .then((v) => {
        setErrors((e) => without(e, key));
        setDrafts((d) => without(d, key));
        setSettings(v);
      })
      .catch((e) => setErrors((prev) => ({ ...prev, [key]: errorMessage(e) })));
  };

  // A draft whose saved value changed underneath it, to a different value.
  const conflict = fields
    .map((f) => [f, drafts[f.key]] as const)
    .find(([f, d]) => d && d.base !== f.value && d.text !== asText(f.value));

  return (
    <>
      <p className="settings-target muted small">
        Changes are saved when valid.{" "}
        {view?.projectPath ? (
          <>
            Model settings go to <code>{homePath(view.projectPath)}</code>; appearance and editor to{" "}
            <code>{homePath(view.userPath)}</code>.
          </>
        ) : (
          <>
            Saved in <code>{homePath(view?.userPath ?? "config.toml")}</code>.
          </>
        )}
      </p>
      {view && view.diagnostics.length > 0 && (
        <ul className="settings-diagnostics" aria-label="Problems in the settings files">
          {view.diagnostics.map((d) => (
            <li key={`${d.file}:${d.line}:${d.message}`}>
              <StatusIcon
                status={d.severity === "error" ? "failed" : "open"}
                size={12}
                label={d.severity}
              />
              <code>
                {homePath(d.file)}:{d.line}
              </code>
              <span>{d.message}</span>
            </li>
          ))}
        </ul>
      )}
      <Tabs.Root
        className="settings-body"
        orientation="vertical"
        value={section}
        onValueChange={(v) => setSection(v as Section | "prompts")}
      >
        <Tabs.List className="settings-tabs" aria-label="Sections">
          {SECTIONS.map((s) => (
            <Tabs.Trigger key={s.id} value={s.id} className="settings-tab">
              {s.title}
            </Tabs.Trigger>
          ))}
          {prompts && (
            <Tabs.Trigger value="prompts" className="settings-tab">
              Prompts
            </Tabs.Trigger>
          )}
        </Tabs.List>
        {SECTIONS.map((s) => (
          <Tabs.Content key={s.id} value={s.id} className="settings-panel">
            {fields
              .filter((f) => f.section === s.id)
              .map((f) => (
                <FieldRow
                  key={f.key}
                  field={f}
                  error={errors[f.key]}
                  draft={drafts[f.key]?.text}
                  onDraft={onDraft}
                  onCommit={commit}
                />
              ))}
          </Tabs.Content>
        ))}
        {prompts && (
          <Tabs.Content value="prompts" className="settings-panel">
            <PromptsPanel prompts={prompts} readOnly={readOnly} />
          </Tabs.Content>
        )}
      </Tabs.Root>
      {conflict && (
        <MergeDialog
          field={conflict[0]}
          draft={conflict[1] as Draft}
          onKeepMine={() =>
            setDrafts((d) => ({
              ...d,
              [conflict[0].key]: { text: conflict[1]?.text ?? "", base: conflict[0].value },
            }))
          }
          onTakeTheirs={() => setDrafts((d) => without(d, conflict[0].key))}
        />
      )}
    </>
  );
}

/** Settings › Prompts (spec/09 §5.4, spec/08): this project's prompt copies. */
function PromptsPanel({ prompts, readOnly }: { prompts: PromptStatus[]; readOnly: boolean }) {
  const changed = prompts.filter((p) => p.customised).length;
  return (
    <div className="prompts-panel">
      <p className="muted small">
        Each role&apos;s prompt is a file in <code>.qboot/prompts/</code>. Edit it in your editor;
        reset restores the shipped default.
      </p>
      <ul className="prompt-list" aria-label="Prompts">
        {prompts.map((p) => (
          <li key={p.role}>
            <span className="mono">{p.role}</span>
            {p.customised ? (
              <Badge tone="warning">changed</Badge>
            ) : (
              <span className="faint small">default</span>
            )}
            {!readOnly && (
              <button
                className="button button-ghost"
                aria-disabled={!p.customised}
                onClick={() => p.customised && void resetPrompts(p.role)}
              >
                Reset to default
              </button>
            )}
          </li>
        ))}
      </ul>
      {!readOnly && (
        <button
          className="button"
          aria-disabled={changed === 0}
          onClick={() => changed > 0 && void resetPrompts(null)}
        >
          Reset all prompts
        </button>
      )}
    </div>
  );
}

/** Settings sheet (spec/09 §5.4): M2 sections Model, Appearance and Editor. */
export function SettingsSheet() {
  const open = useUi((s) => s.overlay === "settings");
  const close = useUi((s) => s.close);
  return (
    <Dialog open={open} onClose={close} title="Settings" width={820} className="settings">
      <SettingsBody />
    </Dialog>
  );
}
