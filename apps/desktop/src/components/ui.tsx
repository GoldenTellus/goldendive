import type { HTMLAttributes, ReactNode } from "react";
import { Glass } from "glisse";

export type PillTone = "ok" | "warn" | "bad" | "info" | "neutral";

export function StatusPill({ tone = "neutral", children, title }: { tone?: PillTone; children: ReactNode; title?: string }) {
  return (
    <span className={`gd-pill gd-pill-${tone}`} title={title}>
      {children}
    </span>
  );
}

export interface CardProps extends Omit<HTMLAttributes<HTMLDivElement>, "title"> {
  title?: ReactNode;
  subtitle?: ReactNode;
  badge?: ReactNode;
  actions?: ReactNode;
  testId?: string;
  children: ReactNode;
}

export function Card({ title, subtitle, badge, actions, testId, children, className, style, ...rest }: CardProps) {
  const hasHeader = Boolean(title || subtitle || badge || actions);
  return (
    <Glass
      className={`gd-card ${className ?? ""}`}
      data-testid={testId}
      style={{ borderRadius: 22, padding: 20, width: "100%", boxSizing: "border-box", ...style }}
      {...rest}
    >
      {hasHeader && (
        <div className="gd-card-header">
          <div className="gd-card-heading">
            {title && <div className="gd-card-title">{title}</div>}
            {subtitle && <div className="gd-card-subtitle">{subtitle}</div>}
          </div>
          {(badge || actions) && (
            <div className="gd-card-right">
              {badge}
              {actions}
            </div>
          )}
        </div>
      )}
      {children}
    </Glass>
  );
}

export function Row({
  label,
  hint,
  children,
  htmlFor,
}: {
  label: ReactNode;
  hint?: ReactNode;
  children: ReactNode;
  htmlFor?: string;
}) {
  return (
    <div className="gd-row">
      <div className="gd-row-text">
        <label className="gd-row-label" htmlFor={htmlFor}>
          {label}
        </label>
        {hint && <div className="gd-hint">{hint}</div>}
      </div>
      <div className="gd-row-control">{children}</div>
    </div>
  );
}

export function DemoBanner({ children }: { children: ReactNode }) {
  return (
    <div className="gd-demo-banner" role="note">
      <span className="gd-demo-tag">DEMO</span>
      <span>{children}</span>
    </div>
  );
}

export function Notice({ tone = "info", children }: { tone?: "info" | "warn" | "bad" | "ok"; children: ReactNode }) {
  return <div className={`gd-notice gd-notice-${tone}`}>{children}</div>;
}

export function FieldValue({ label, value, testId }: { label: string; value: ReactNode; testId?: string }) {
  return (
    <div className="gd-field-value" data-testid={testId}>
      <div className="gd-field-label">{label}</div>
      <div className="gd-field-content">{value}</div>
    </div>
  );
}

export function ButtonRow({ children }: { children: ReactNode }) {
  return <div className="gd-button-row">{children}</div>;
}

export function EmptyState({ children }: { children: ReactNode }) {
  return <div className="gd-empty">{children}</div>;
}
