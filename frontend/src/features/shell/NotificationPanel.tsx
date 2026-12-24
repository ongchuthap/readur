import type { ReactElement } from 'react';
import { Button as RACButton, Heading } from 'react-aria-components';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { Button, IconButton } from '../../ui';
import { CheckCircle, Close, Error as ErrorIcon, Info, Warning } from '../../ui/icons';
import { formatRelativeTime } from '../../lib/relativeTime';
import type { Notification, NotificationType } from '../../types/notification';
import type { Alerts } from './useAlerts';
import styles from './NotificationPanel.module.css';

const TYPE_ICON: Record<NotificationType, ReactElement> = {
  success: <CheckCircle fontSize="inherit" />,
  error: <ErrorIcon fontSize="inherit" />,
  warning: <Warning fontSize="inherit" />,
  info: <Info fontSize="inherit" />,
};

const TYPE_FALLBACK: Record<NotificationType, string> = {
  success: 'Success',
  error: 'Error',
  warning: 'Warning',
  info: 'Info',
};

export interface NotificationPanelProps {
  alerts: Alerts;
  onClose: () => void;
}

/** Contents of the alerts popover: the list with read and clear actions. One that is about a page opens it. */
export function NotificationPanel({ alerts: list, onClose }: NotificationPanelProps) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { alerts, unreadCount, markAsRead, markAllAsRead, clear, clearAll } = list;

  const press = (n: Notification) => {
    markAsRead(n.id);
    if (!n.actionUrl) return;
    onClose();
    navigate(n.actionUrl);
  };

  return (
    <div className={styles.panel}>
      <div className={styles.header}>
        <Heading slot="title" className={styles.title}>
          {t('notifications.title', 'Notifications')}
        </Heading>
        {unreadCount > 0 ? (
          <span className={styles.count}>
            {t('shell.alerts.unread', { count: unreadCount, defaultValue: '{{count}} unread' })}
          </span>
        ) : null}
        <IconButton
          size="sm"
          className={styles.close}
          label={t('shell.alerts.close', 'Close notifications')}
          icon={<Close fontSize="inherit" />}
          onPress={onClose}
        />
      </div>

      {alerts.length === 0 ? (
        <p className={styles.empty}>{t('notifications.noNotifications', 'No notifications')}</p>
      ) : (
        <>
          <div className={styles.actions}>
            <Button size="sm" variant="ghost" onPress={markAllAsRead} isDisabled={unreadCount === 0}>
              {t('notifications.markAllAsRead', 'Mark all as read')}
            </Button>
            <Button size="sm" variant="ghost" onPress={clearAll}>
              {t('notifications.clearAll', 'Clear all')}
            </Button>
          </div>
          <ul className={styles.list} aria-label={t('notifications.title', 'Notifications')}>
            {alerts.map((n) => {
              const typeWord = t(`shell.alerts.type.${n.type}`, TYPE_FALLBACK[n.type]);
              return (
                <li key={n.id} className={styles.item} data-unread={n.read ? undefined : 'true'}>
                  <RACButton
                    className={styles.itemBody}
                    onPress={() => press(n)}
                    aria-label={`${n.read ? '' : `${t('shell.alerts.new', 'New')}: `}${typeWord}: ${n.title}`}
                    aria-describedby={`notification-${n.id}-message`}
                  >
                    <span className={styles.icon} data-type={n.type} aria-hidden="true">
                      {TYPE_ICON[n.type] ?? TYPE_ICON.info}
                    </span>
                    <span className={styles.text}>
                      <span className={styles.itemTitle}>
                        {n.read ? null : <span className={styles.unreadDot} data-unread-dot aria-hidden="true" />}
                        <span className={styles.itemName}>{n.title}</span>
                      </span>
                      <span id={`notification-${n.id}-message`} className={styles.message}>
                        {n.message}
                      </span>
                      <time className={styles.time} dateTime={new Date(n.timestamp).toISOString()}>
                        {formatRelativeTime(n.timestamp)}
                      </time>
                    </span>
                  </RACButton>
                  <IconButton
                    size="sm"
                    className={styles.dismiss}
                    label={t('shell.alerts.dismiss', { title: n.title, defaultValue: 'Dismiss {{title}}' })}
                    icon={<Close fontSize="inherit" />}
                    onPress={() => clear(n.id)}
                  />
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
