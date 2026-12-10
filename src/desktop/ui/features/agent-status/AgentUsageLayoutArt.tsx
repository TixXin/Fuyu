import type { AgentUsageLayout } from "./agentSettings";
import "./AgentUsageLayoutArt.css";

const LEVELS = ["low", "medium", "high"] as const;

export function AgentUsageLayoutArt({ layout }: { layout: AgentUsageLayout }) {
  if (layout === "strip") {
    return (
      <span className="usage-art usage-art--strip">
        {LEVELS.map((level) => <i key={level} className={`usage-art__strip usage-art--${level}`} />)}
      </span>
    );
  }
  if (layout === "chips") {
    return (
      <span className="usage-art usage-art--chips">
        {LEVELS.map((level) => <i key={level} className={`usage-art__pill usage-art--${level}`} />)}
      </span>
    );
  }
  if (layout === "rings") {
    return (
      <span className="usage-art usage-art--rings">
        {LEVELS.map((level) => (
          <svg key={level} className={`usage-art__ring usage-art--${level}`} width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
            <path className="usage-art__ring-track" d="M 2.3 8.1 A 8 8 0 0 1 17.7 8.1" />
            <path className="usage-art__ring-arc" d="M 2.3 8.1 A 8 8 0 0 1 17.7 8.1" pathLength={100} strokeDasharray="76 105" />
            <path className="usage-art__ring-track" d="M 2.3 11.9 A 8 8 0 0 0 17.7 11.9" />
            <path className="usage-art__ring-arc" d="M 2.3 11.9 A 8 8 0 0 0 17.7 11.9" pathLength={100} strokeDasharray="48 105" />
            <circle className="usage-art__ring-core" cx="10" cy="10" r="3" />
          </svg>
        ))}
      </span>
    );
  }
  if (layout === "tiles") {
    return (
      <span className="usage-art usage-art--tiles">
        {LEVELS.map((level) => <i key={level} className={`usage-art__tile usage-art--${level}`} />)}
      </span>
    );
  }
  if (layout === "lead") {
    return (
      <span className="usage-art usage-art--lead">
        <i className="usage-art__track usage-art--high" />
        <span className="usage-art__dots">{LEVELS.map((level) => <i key={level} className={`usage-art__dot usage-art--${level}`} />)}</span>
      </span>
    );
  }
  if (layout === "ruler") {
    return (
      <span className="usage-art usage-art--ruler">
        <i className="usage-art__scale" />
        {[18, 52, 88].map((spot) => <i key={spot} className="usage-art__pin" style={{ left: `${spot}%` }} />)}
      </span>
    );
  }
  return (
    <span className="usage-art usage-art--table">
      {LEVELS.map((level) => <i key={level} className={`usage-art__line usage-art--${level}`} />)}
    </span>
  );
}
