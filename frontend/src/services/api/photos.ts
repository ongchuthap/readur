import api from './client'
import type {
  ChangeFaceGroup,
  ChangePhotos,
  FaceGroup,
  FaceGroupPage,
  FaceQuestion,
  FaceSettings,
  FoundPlace,
  GroupedFace,
  MapConfig,
  MapPlaces,
  MoveFaces,
  PartyKind,
  PhotoAlbum,
  PhotoCluster,
  PhotoDetail,
  PhotoMonth,
  PhotoPage,
  PhotoStatus,
  Position,
} from '../../types/generated'

/** Which photos (`PhotoFilter` on the server). Everything given has to hold. */
export interface PhotoFilter {
  query?: string
  /** YYYY-MM-DD, both ends included. */
  from?: string
  to?: string
  party_id?: string
  face_group_id?: string
  album_id?: string
  favorite?: boolean
  located?: boolean
  /** west,south,east,north */
  bounds?: string
  /** Pictures of papers instead of photos. */
  papers?: boolean
}

const blobUrl = async (path: string): Promise<string> => {
  const { data } = await api.get<Blob>(path, { responseType: 'blob' })
  return URL.createObjectURL(data)
}

/** Photos (`/photos`). A photo is a document too: names, labels, groups and deleting are there. */
export const photoService = {
  list: (filter: PhotoFilter, page: { limit?: number; cursor?: string } = {}) =>
    api.get<PhotoPage>('/photos', { params: { ...filter, ...page } }),
  months: (filter: PhotoFilter) => api.get<PhotoMonth[]>('/photos/months', { params: filter }),
  albums: () => api.get<PhotoAlbum[]>('/photos/albums'),
  status: () => api.get<PhotoStatus>('/photos/status'),
  get: (id: string) => api.get<PhotoDetail>(`/photos/${id}`),
  change: (change: ChangePhotos) => api.patch<number>('/photos', change),
  /** The picture upright, as an object URL the caller owns. */
  image: (id: string, size: 'thumb' | 'large') => blobUrl(`/photos/${id}/image?size=${size}`),
}

/** The people in photos (`/faces`): groups of faces that look alike. */
export const faceService = {
  groups: (params: { hidden?: boolean; named?: boolean; min_photos?: number; limit?: number; offset?: number }) =>
    api.get<FaceGroupPage>('/faces/groups', { params }),
  change: (groupId: string, change: ChangeFaceGroup) => api.patch<FaceGroup>(`/faces/groups/${groupId}`, change),
  faces: (groupId: string) => api.get<GroupedFace[]>(`/faces/groups/${groupId}/faces`, { params: { limit: 1000 } }),
  /** `other` is the same person as `groupId`, which stays. */
  merge: (groupId: string, other: string) => api.post<FaceGroup>(`/faces/groups/${groupId}/merge`, { other_id: other }),
  markDistinct: (groupId: string, other: string) => api.post(`/faces/groups/${groupId}/distinct`, { other_id: other }),
  questions: () => api.get<FaceQuestion[]>('/faces/questions'),
  move: (request: MoveFaces) => api.post<number>('/faces/move', request),
  setEnabled: (enabled: boolean) => api.put<FaceSettings>('/faces/settings', { enabled }),
  /** Deletes everything read from faces and stops looking for them. */
  forgetAll: () => api.delete('/faces'),
  /** A face cut out of its photo, as an object URL the caller owns. */
  image: (faceId: string) => blobUrl(`/faces/${faceId}/image`),
}

/** The map (`/map`). */
export const mapService = {
  config: () => api.get<MapConfig>('/map/config'),
  photos: (filter: PhotoFilter, zoom: number) => api.get<PhotoCluster[]>('/map/photos', { params: { ...filter, zoom } }),
  places: (params: { kind?: PartyKind; party_id?: string } = {}) => api.get<MapPlaces>('/map/places', { params }),
  search: (query: string, online = false) => api.get<FoundPlace[]>('/map/search', { params: { query, online } }),
  /** Puts an address exactly where it is; null takes the pin away. */
  pin: (address: string, position: Position | null) => api.put('/map/pins', { address, position }),
  tile: (z: number, x: number, y: number) => blobUrl(`/map/tiles/${z}/${x}/${y}`),
}
