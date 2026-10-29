import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { LoaderCircle, X } from "lucide-react";
import { errorText } from "../lib/api";
import type { Notice } from "../lib/types";

export function Button({ children, variant = "default", busy, className = "", ...props }: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "default" | "primary" | "danger" | "ghost"; busy?: boolean;
}) {
  return <button {...props} className={`button ${variant} ${className}`} disabled={props.disabled || busy}>
    {busy && <LoaderCircle size={16} className="spin" />}{children}
  </button>;
}
export function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return <label className="field"><span>{label}</span>{children}{hint && <small>{hint}</small>}</label>;
}
export function Toggle({ label, checked, onChange, hint, disabled }: {
  label: string; checked: boolean; onChange: (checked: boolean) => void; hint?: string; disabled?: boolean;
}) {
  return <label className={`toggle-row ${disabled ? "disabled" : ""}`}>
    <div><span>{label}</span>{hint && <small>{hint}</small>}</div>
    <input type="checkbox" role="switch" checked={checked} disabled={disabled} onChange={e => onChange(e.target.checked)} />
  </label>;
}
export function Modal({ title, children, onClose, wide }: { title: string; children: ReactNode; onClose: () => void; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { const dialog = ref.current; dialog?.showModal(); return () => dialog?.close(); }, []);
  return <dialog ref={ref} className={`modal ${wide ? "wide" : ""}`} onCancel={e => { e.preventDefault(); onClose(); }}>
    <header><h2>{title}</h2><Button variant="ghost" aria-label="关闭弹窗" onClick={onClose}><X size={18} /></Button></header>
    <div className="modal-content">{children}</div>
  </dialog>;
}
export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return <div className="empty"><h3>{title}</h3><div>{children}</div></div>;
}
export function useAction(notify: Notice) {
  const [busy, setBusy] = useState("");
  const run = async (key: string, action: () => Promise<void>) => {
    if (busy) return;
    setBusy(key);
    try { await action(); } catch (e) { notify(errorText(e), "error"); } finally { setBusy(""); }
  };
  return { busy, run };
}
export function duration(started: number, current: number) {
  const elapsed = Math.max(0, current - started);
  return `${Math.floor(elapsed / 3600).toString().padStart(2, "0")}:${Math.floor(elapsed % 3600 / 60).toString().padStart(2, "0")}:${(elapsed % 60).toString().padStart(2, "0")}`;
}