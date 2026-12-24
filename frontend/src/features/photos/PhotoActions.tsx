import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { documentService, faceService, photoService } from '../../services/api';
import type { Photo } from '../../types/generated';
import { BulkActionBar, Button, Dialog, useToast, type BulkAction } from '../../ui';
import { CalendarToday, Delete, Description, Favorite, Folder, Image, LocationOn, PersonOutline } from '../../ui/icons';
import { AddToGroupDialog } from '../groups';
import { bulkDeleteResult, toneOf } from '../intake/attention/outcome';
import { DeletionNote, useDeletedToast } from '../trash';
import { notifyPhotosChanged } from './events';
import { TakenDialog } from './TakenDialog';
import { usePhotoChange } from './usePhotoData';

const LocationDialog = lazy(() => import('../map/LocationDialog'));

export interface PhotoActionsProps {
  selected: Photo[];
  onClear: () => void;
  /** The group of faces on screen; offers taking photos out of it. */
  faceGroup?: string | null;
  /** Pictures of papers are on screen. */
  papers: boolean;
}

type Open = 'album' | 'taken' | 'place' | 'delete' | null;

/** What can be done with the photos the user ticked. */
export function PhotoActions({ selected, onClear, faceGroup, papers }: PhotoActionsProps) {
  const { t } = useTranslation();
  const { run } = usePhotoChange();
  const [open, setOpen] = useState<Open>(null);
  const ids = selected.map((p) => p.id);
  const close = () => setOpen(null);
  const allFavorite = selected.length > 0 && selected.every((p) => p.favorite);

  const change = async (what: () => Promise<unknown>) => {
    if (await run(what)) onClear();
  };
  const notThem = (group: string) =>
    change(async () => {
      const { data } = await faceService.faces(group);
      const wrong = data.filter((f) => ids.includes(f.photo_id)).map((f) => f.id);
      if (wrong.length > 0) await faceService.move({ face_ids: wrong });
    });

  const actions: BulkAction[] = [
    {
      id: 'favorite',
      label: allFavorite ? t('photos.unfavorite', 'Not a favourite') : t('photos.favorite', 'Favourite'),
      icon: <Favorite fontSize="small" />,
      onPress: () => void change(() => photoService.change({ ids, favorite: !allFavorite })),
    },
    { id: 'album', label: t('photos.addToAlbum', 'Add to album'), icon: <Folder fontSize="small" />, onPress: () => setOpen('album') },
    { id: 'taken', label: t('photos.dateTime', 'Date and time'), icon: <CalendarToday fontSize="small" />, onPress: () => setOpen('taken') },
    { id: 'place', label: t('photos.place', 'Place'), icon: <LocationOn fontSize="small" />, onPress: () => setOpen('place') },
    ...(faceGroup
      ? [{ id: 'notThem', label: t('photos.notThem', 'Not this person'), icon: <PersonOutline fontSize="small" />, onPress: () => void notThem(faceGroup) }]
      : []),
    {
      id: 'kind',
      label: papers ? t('photos.isPhoto', 'This is a photo') : t('photos.isPaper', 'This is a document'),
      icon: papers ? <Image fontSize="small" /> : <Description fontSize="small" />,
      onPress: () => void change(() => photoService.change({ ids, is_photo: papers })),
    },
    { id: 'delete', label: t('photos.delete', 'Delete'), icon: <Delete fontSize="small" />, tone: 'danger', onPress: () => setOpen('delete') },
  ];

  return (
    <>
      <BulkActionBar count={selected.length} onClear={onClear} actions={actions} />
      <AddToGroupDialog
        isOpen={open === 'album'}
        onClose={close}
        documentIds={ids}
        onAdded={() => {
          notifyPhotosChanged();
          onClear();
        }}
      />
      <TakenDialog photos={selected} isOpen={open === 'taken'} onClose={close} />
      <DeletePhotosDialog ids={ids} isOpen={open === 'delete'} onClose={close} onDeleted={onClear} />
      {open === 'place' ? (
        <Suspense fallback={null}>
          <LocationDialog
            title={t('photos.placeTitle', 'Where was it taken?')}
            initial={at(selected[0])}
            canRemove={selected.some((p) => p.lat !== null)}
            onClose={close}
            onSave={(position) =>
              run(() => photoService.change(position ? { ids, position } : { ids, remove_position: true }))
            }
          />
        </Suspense>
      ) : null}
    </>
  );
}

const at = (photo: Photo | undefined) =>
  photo && photo.lat !== null && photo.lon !== null ? { lat: photo.lat, lon: photo.lon } : null;

/** A photo is a document: deleting it here deletes it everywhere. */
export function DeletePhotosDialog({
  ids,
  isOpen,
  onClose,
  onDeleted,
}: {
  ids: string[];
  isOpen: boolean;
  onClose: () => void;
  onDeleted: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const sayDeleted = useDeletedToast();
  const [busy, setBusy] = useState(false);
  const count = ids.length;

  const remove = async () => {
    setBusy(true);
    try {
      const { data } = await documentService.bulkDelete(ids);
      const { outcome, deleted, gone } = bulkDeleteResult(data, ids);
      sayDeleted({
        title: t('photos.deleted', { count: deleted, defaultValue: '{{count}} photos deleted', defaultValue_one: '1 photo deleted' }),
        tone: toneOf(outcome),
        ids: [...gone],
        inTrash: data.in_trash,
      });
      onClose();
      onDeleted();
      notifyPhotosChanged();
    } catch {
      toast.show({ title: t('photos.deleteFailed', 'Could not delete the photos'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      role="alertdialog"
      size="sm"
      isOpen={isOpen}
      onOpenChange={(next) => !next && !busy && onClose()}
      title={t('photos.deleteTitle', { count, defaultValue: 'Delete {{count}} photos?', defaultValue_one: 'Delete 1 photo?' })}
      actions={
        <>
          <Button variant="ghost" isDisabled={busy} onPress={onClose}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="danger-solid" isPending={busy} onPress={() => void remove()}>
            {t('photos.delete', 'Delete')}
          </Button>
        </>
      }
    >
      <DeletionNote />
    </Dialog>
  );
}
