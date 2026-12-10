export interface TodoItem {
  id: string;
  titleZh: string;
  titleEn: string;
  customTitle?: string;
  done: boolean;
  pinned: boolean;
  temp?: boolean;
}

export interface AgentApproval {
  id: string;
  agent: string;
  icon: string;
  host: string;
  command: string;
  state: "pending" | "approved" | "denied";
}

export interface StagedFile {
  id: string;
  name: string;
  size: string;
  kind: string;
}
