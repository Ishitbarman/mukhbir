import { useEffect, useRef, useState } from "react";
import { RuleFacts } from "./RuleFacts";
import type { Source } from "./source";
import type { BlockPreview } from "./types";

type Step =
  | { name: "idle"; problem?: string }
  | { name: "looking" }
  | { name: "showing"; preview: BlockPreview; isAsking: boolean; problem?: string }
  | { name: "done"; app: string };

interface Props {
  source: Source;
  /** The connection whose program to block. */
  rowId: string;
  onShowBlocked: () => void;
}

/** Shows the exact rule first. Only then can you block. */
export function BlockPanel({ source, rowId, onShowBlocked }: Props) {
  const [step, setStep] = useState<Step>({ name: "idle" });
  const isGone = useRef(false);
  const rule = useRef<HTMLElement>(null);
  const isShowing = step.name === "showing";
  // The rule is the point of this step, and it can be below the edge of the window.
  useEffect(() => {
    if (isShowing) rule.current?.scrollIntoView();
  }, [isShowing]);
  useEffect(() => {
    isGone.current = false;
    return () => void (isGone.current = true);
  }, []);
  // Windows can take minutes to answer, and by then this may no longer be on screen.
  const show = (next: Step) => {
    if (!isGone.current) setStep(next);
  };

  const look = () => {
    setStep({ name: "looking" });
    source.previewBlock(rowId).then(
      (preview) => show({ name: "showing", preview, isAsking: false }),
      (error: unknown) => show({ name: "idle", problem: String(error) }),
    );
  };
  const block = (preview: BlockPreview) => {
    setStep({ name: "showing", preview, isAsking: true });
    source.blockApp(preview.id).then(
      () => show({ name: "done", app: preview.app }),
      (error: unknown) => show({ name: "showing", preview, isAsking: false, problem: String(error) }),
    );
  };

  if (step.name === "done") {
    return (
      <div className="block" role="status">
        <p>{step.app} is blocked.</p>
        <button type="button" onClick={onShowBlocked}>
          See blocked apps
        </button>
      </div>
    );
  }
  if (step.name !== "showing") {
    return (
      <div className="block">
        <button type="button" disabled={step.name === "looking"} onClick={look}>
          Block this app…
        </button>
        {step.name === "idle" && step.problem && <p role="alert">Can't block it: {step.problem}.</p>}
      </div>
    );
  }
  const { preview, isAsking, problem } = step;
  return (
    <section ref={rule} className="block" aria-label={`Block ${preview.app}`}>
      <h2>Block {preview.app}?</h2>
      <p>Mukhbir will add this rule to Windows Firewall, and nothing else:</p>
      <RuleFacts rule={preview.rule} />
      <ul>
        {preview.warnings.map((warning) => (
          <li key={warning}>{warning}</li>
        ))}
      </ul>
      {preview.canChange ? (
        <p className="muted">Windows will ask for permission. You can undo this at any time.</p>
      ) : (
        <p className="muted">Blocking works only when Mukhbir is installed in Program Files.</p>
      )}
      {problem && <p role="alert">Not blocked: {problem}.</p>}
      <button
        type="button"
        className="danger"
        disabled={isAsking || !preview.canChange}
        onClick={() => block(preview)}
      >
        {isAsking ? "Waiting for Windows…" : "Block"}
      </button>{" "}
      <button type="button" disabled={isAsking} onClick={() => setStep({ name: "idle" })}>
        Cancel
      </button>
    </section>
  );
}
