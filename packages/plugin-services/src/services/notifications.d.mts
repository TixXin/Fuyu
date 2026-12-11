import type { ServiceDefinition } from "../define.mjs";

export type NotificationAction = {
  id: string;
  title: string;
};

export type NotificationShowParams = {
  id?: string;
  title: string;
  body?: string;
  actions?: NotificationAction[];
  silent?: boolean;
};

export type NotificationShowResult = {
  id: string;
  shown: boolean;
};

export type NotificationsPermissionStatus = {
  declared: boolean;
  granted: boolean;
  osReady: boolean;
};

export type NotificationActionEvent = {
  id: string;
  action: string | null;
  at: number;
};

export type NotificationsMethods = {
  permissions(): NotificationsPermissionStatus;
  show(params: NotificationShowParams): NotificationShowResult;
  close(params: { id: string }): { closed: boolean };
};

export type NotificationsEvents = {
  action: NotificationActionEvent;
};

export declare const NOTIFICATION_MAX_ACTIONS: number;

/** @since 0.3.17-beta.5 */
export const notificationsV1: ServiceDefinition<NotificationsMethods, NotificationsEvents, {}>;
