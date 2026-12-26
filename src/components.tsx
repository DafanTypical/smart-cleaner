import { useEffect, ReactNode } from "react";
import { X, ChevronLeft, ChevronRight } from "lucide-react";
import { num } from "./model";
import { t } from "./i18n";
export function Modal({
  children,
  title,
  close,
  wide = false,
}: {
  children: ReactNode;
  title: string;
  close?: () => void;
  wide?: boolean;
}) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") close?.();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [close]);
  return (
    <div
      className="overlay"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close?.();
      }}
    >
      <section
        role="dialog"
        aria-modal
        className={"panel modal " + (wide ? "wide" : "")}
      >
        <div className="row">
          <h2>{title}</h2>
          <span className="grow" />
          {close && (
            <button className="icon" aria-label={t("close")} onClick={close}>
              <X />
            </button>
          )}
        </div>
        {children}
      </section>
    </div>
  );
}
export function Pager({
  count,
  offset,
  set,
}: {
  count: number;
  offset: number;
  set: (v: number) => void;
}) {
  return (
    <div className="row pager">
      <small>
        {count
          ? num(offset + 1) +
            "–" +
            num(Math.min(offset + 100, count)) +
            " " +
            t("of") +
            " " +
            num(count)
          : t("no_results")}
      </small>
      <span className="grow" />
      {count > 100 && (
        <>
          <button
            className="icon"
            disabled={!offset}
            onClick={() => set(offset - 100)}
          >
            <ChevronLeft />
          </button>
          <button
            className="icon"
            disabled={offset + 100 >= count}
            onClick={() => set(offset + 100)}
          >
            <ChevronRight />
          </button>
        </>
      )}
    </div>
  );
}
