import { useCallback, useEffect, useMemo, useState } from 'react';
import { useNotifications } from '../../contexts/NotificationContext';
import { notificationService, type ServerNotification } from '../../services/api';
import type { Notification, NotificationType } from '../../types/notification';

export const ALERTS_POLL_MS = 60_000;
const MAX_SHOWN = 50;
const TYPES: readonly string[] = ['success', 'error', 'info', 'warning'];

function fromServer(n: ServerNotification): Notification {
  return {
    id: n.id,
    type: TYPES.includes(n.notification_type) ? (n.notification_type as NotificationType) : 'info',
    title: n.title,
    message: n.message,
    timestamp: new Date(n.created_at),
    read: n.read,
    // Only a page of this app, never another site.
    actionUrl: n.action_url && /^\/(?!\/)/.test(n.action_url) ? n.action_url : undefined,
  };
}

/**
 * What the bell shows: what happened in this tab, and what the server tells of (reminders, rules,
 * syncs), the newest first. The server's part is read again every minute while the tab is looked at.
 */
export function useAlerts() {
  const local = useNotifications();
  const [server, setServer] = useState<Notification[]>([]);

  const refresh = useCallback(async () => {
    try {
      const res = await notificationService.list(MAX_SHOWN);
      if (Array.isArray(res?.data)) setServer(res.data.map(fromServer));
    } catch {
      /* keep what we had */
    }
  }, []);

  useEffect(() => {
    const look = () => {
      if (document.visibilityState !== 'hidden') void refresh();
    };
    look();
    const timer = setInterval(look, ALERTS_POLL_MS);
    document.addEventListener('visibilitychange', look);
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', look);
    };
  }, [refresh]);

  /** Shows the change at once, tells the server, and shows what it says when that fails. */
  const change = (next: (list: Notification[]) => Notification[], send: () => Promise<unknown>) => {
    setServer(next);
    void send().catch(refresh);
  };

  const alerts = useMemo(
    () => [...local.notifications, ...server].sort((a, b) => b.timestamp.getTime() - a.timestamp.getTime()),
    [local.notifications, server],
  );
  const told = (id: string) => server.some((n) => n.id === id);

  return {
    alerts,
    unreadCount: alerts.filter((n) => !n.read).length,
    refresh,
    markAsRead: (id: string) => {
      if (!told(id)) return local.markAsRead(id);
      change(
        (list) => list.map((n) => (n.id === id ? { ...n, read: true } : n)),
        () => notificationService.markRead(id),
      );
    },
    markAllAsRead: () => {
      local.markAllAsRead();
      if (server.some((n) => !n.read)) {
        change((list) => list.map((n) => ({ ...n, read: true })), notificationService.markAllRead);
      }
    },
    clear: (id: string) => {
      if (!told(id)) return local.clearNotification(id);
      change(
        (list) => list.filter((n) => n.id !== id),
        () => notificationService.delete(id),
      );
    },
    clearAll: () => {
      local.clearAll();
      if (server.length) change(() => [], notificationService.deleteAll);
    },
  };
}

export type Alerts = ReturnType<typeof useAlerts>;
