import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { photoService } from '../../services/api';
import type { Photo } from '../../types/generated';
import { Button, Dialog, Segmented, TextField } from '../../ui';
import { usePhotoChange } from './usePhotoData';
import styles from './Photos.module.css';

export interface TakenDialogProps {
  photos: readonly Pick<Photo, 'id' | 'taken_at'>[];
  isOpen: boolean;
  onClose: () => void;
}

const MINUTES = 60;

/** Sets when photos were taken, or moves it by some hours for a camera whose clock was wrong. */
export function TakenDialog({ photos, isOpen, onClose }: TakenDialogProps) {
  const { t } = useTranslation();
  const { run, busy } = usePhotoChange();
  const [how, setHow] = useState<'shift' | 'set'>('set');
  const [when, setWhen] = useState('');
  const [hours, setHours] = useState('');
  const first = photos[0]?.taken_at;

  useEffect(() => {
    if (!isOpen) return;
    setHow(photos.length > 1 ? 'shift' : 'set');
    setWhen(first?.slice(0, 16) ?? '');
    setHours('');
    // Only when it opens: a refresh of the list must not undo what is being typed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen]);

  const shift = Math.round(Number(hours.trim().replace(',', '.').replace('−', '-')) * MINUTES);
  const isValid = how === 'set' ? when !== '' : Number.isFinite(shift) && shift !== 0;

  const save = async () => {
    const ids = photos.map((p) => p.id);
    const change = how === 'set' ? { ids, taken_at: `${when}:00` } : { ids, shift_minutes: shift };
    if (await run(() => photoService.change(change))) onClose();
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !busy && onClose()}
      size="sm"
      title={t('photos.takenTitle', 'When was it taken?')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={busy}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void save()} isPending={busy} isDisabled={!isValid}>
            {t('common.actions.save')}
          </Button>
        </>
      }
    >
      <div className={styles.stack}>
        <Segmented<'set' | 'shift'>
          label={t('photos.takenHow', 'How to change it')}
          items={[
            { id: 'set', label: t('photos.takenSet', 'Set the time') },
            { id: 'shift', label: t('photos.takenShift', 'Move the time') },
          ]}
          value={how}
          onChange={setHow}
        />
        {how === 'set' ? (
          <TextField label={t('photos.dateTime', 'Date and time')} type="datetime-local" value={when} onChange={setWhen} />
        ) : (
          <TextField
            label={t('photos.takenHours', 'Hours to add')}
            description={t('photos.takenHoursHint', 'For a camera set to another time zone: 7, or −1.5 to go back.')}
            value={hours}
            onChange={setHours}
          />
        )}
      </div>
    </Dialog>
  );
}
