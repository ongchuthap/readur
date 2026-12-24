import api from './client'
import type { Notification } from '../../types/generated'

export type { Notification as ServerNotification } from '../../types/generated'

/** What the server tells the user of: reminders, rules, syncs (`/notifications`). */
export const notificationService = {
  /** The newest first. */
  list: (limit: number) => api.get<Notification[]>('/notifications', { params: { limit } }),
  markRead: (id: string) => api.post(`/notifications/${id}/read`),
  markAllRead: () => api.post('/notifications/read/all'),
  delete: (id: string) => api.delete(`/notifications/${id}`),
  deleteAll: () => api.delete('/notifications'),
}
