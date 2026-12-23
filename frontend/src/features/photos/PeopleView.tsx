import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { faceService } from '../../services/api';
import type { FaceGroup, FaceQuestion, PhotoStatus } from '../../types/generated';
import { Avatar, Button, Card, CoverTile, Dialog, EmptyState, IconButton, Menu, MenuItem, MenuTrigger, Notice } from '../../ui';
import { Face, MoreVert } from '../../ui/icons';
import { LoadFailed } from './LoadFailed';
import { NameDialog, type NameDialogProps } from './NameDialog';
import { PhotoGridSkeleton } from './PhotoGrid';
import { Picture, useFace } from './Picture';
import { usePhotoChange, usePhotoData } from './usePhotoData';
import type { UrlFilter } from './filters';
import styles from './Photos.module.css';

const LIMIT = 500;

export interface PeopleViewProps {
  status: PhotoStatus | null;
  onOpen: (filter: UrlFilter) => void;
}

/** The people in the photos: those with a name, those without, and pairs that may be one. */
export function PeopleView({ status, onOpen }: PeopleViewProps) {
  const { t } = useTranslation();
  const [hidden, setHidden] = useState(false);
  const [everyone, setEveryone] = useState(false);
  const [naming, setNaming] = useState<NameDialogProps['group']>(null);
  const [forgetting, setForgetting] = useState(false);
  const { run, busy } = usePhotoChange();
  const { data, failed, reload } = usePhotoData(`people ${hidden}`, () => faceService.groups({ hidden, limit: LIMIT }));
  const questions = usePhotoData('questions', () => faceService.questions()).data ?? [];

  if (status && !status.faces_installed) {
    return (
      <Notice tone="info" title={t('photos.noModels', 'Face recognition is not installed on this server')}>
        {t('photos.noModelsHint', 'Run scripts/fetch-models.sh on the server, or set MODELS_PATH to where the models are. Faces are only ever looked at on your own server.')}
      </Notice>
    );
  }
  if (status && !status.faces_enabled) {
    return (
      <EmptyState
        icon={<Face fontSize="inherit" />}
        title={t('photos.facesOff', 'Face recognition is off')}
        description={t('photos.facesOffHint', 'When it is on, your server groups the faces in your photos by person. Nothing is sent anywhere.')}
        action={
          <Button variant="primary" isPending={busy} onPress={() => void run(() => faceService.setEnabled(true))}>
            {t('photos.facesTurnOn', 'Turn on')}
          </Button>
        }
      />
    );
  }
  if (failed && !data) return <LoadFailed onRetry={reload} />;
  if (!data) return <PhotoGridSkeleton label={t('photos.loadingPeople', 'Loading people')} rows={1} />;

  const named = data.groups.filter((g) => g.person);
  const unnamed = data.groups.filter((g) => !g.person);
  // Passers-by are in one photo only.
  const shown = everyone || hidden ? unnamed : unnamed.filter((g) => g.photo_count > 1);
  const once = unnamed.length - shown.length;

  const tile = (group: FaceGroup) => (
    <CoverTile
      key={group.id}
      shape="round"
      image={<Picture of={{ face: group.cover_face_id }} />}
      title={group.person?.name ?? t('photos.unnamed', 'No name yet')}
      meta={t('photos.count', { count: group.photo_count, defaultValue: '{{count}} photos', defaultValue_one: '1 photo' })}
      onOpen={() => onOpen(group.person ? { person: group.person.id } : { face: group.id })}
      footer={
        hidden ? (
          <Button size="sm" variant="ghost" onPress={() => void run(() => faceService.change(group.id, { hidden: false }))}>
            {t('photos.show', 'Show again')}
          </Button>
        ) : group.person ? null : (
          <Button size="sm" variant="ghost" onPress={() => setNaming({ id: group.id, cover: group.cover_face_id })}>
            {t('photos.addName', 'Add name')}
          </Button>
        )
      }
    />
  );

  return (
    <div className={styles.stack}>
      <div className={styles.bar}>
        <p className={styles.hint}>
          {t('photos.facesLocal', 'Faces are recognised on your own server; nothing about them is sent anywhere.')}
        </p>
        <MenuTrigger>
          <IconButton label={t('photos.faceOptions', 'Face recognition options')} icon={<MoreVert fontSize="small" />} />
          <Menu
            aria-label={t('photos.faceOptions', 'Face recognition options')}
            onAction={(key) => {
              if (key === 'hidden') setHidden(!hidden);
              if (key === 'off') void run(() => faceService.setEnabled(false));
              if (key === 'forget') setForgetting(true);
            }}
          >
            <MenuItem id="hidden">
              {hidden ? t('photos.showVisible', 'Show the others') : t('photos.showHidden', 'Show hidden people')}
            </MenuItem>
            <MenuItem id="off">{t('photos.facesTurnOff', 'Stop recognising faces')}</MenuItem>
            <MenuItem id="forget" danger>
              {t('photos.facesForget', 'Delete all face data')}
            </MenuItem>
          </Menu>
        </MenuTrigger>
      </div>
      {!hidden && questions.length > 0 ? <Question key={`${questions[0].first.id}${questions[0].second.id}`} question={questions[0]} left={questions.length} /> : null}
      {named.length > 0 ? <ul className={styles.people}>{named.map(tile)}</ul> : null}
      {shown.length > 0 ? (
        <section className={styles.stack}>
          <h2 className={styles.monthHeading}>
            {hidden ? t('photos.hiddenPeople', 'Hidden') : t('photos.unnamedPeople', 'Not named yet')}
          </h2>
          <ul className={styles.people}>{shown.map(tile)}</ul>
        </section>
      ) : null}
      {data.groups.length === 0 ? (
        <EmptyState
          icon={<Face fontSize="inherit" />}
          title={hidden ? t('photos.noHidden', 'Nobody is hidden') : t('photos.noPeople', 'No faces yet')}
          description={hidden ? undefined : t('photos.noPeopleHint', 'People show up here once photos with faces have been read.')}
        />
      ) : null}
      {once > 0 ? (
        <Button variant="ghost" onPress={() => setEveryone(true)}>
          {t('photos.showOnce', { count: once, defaultValue: 'Show {{count}} people who are in one photo only', defaultValue_one: 'Show 1 person who is in one photo only' })}
        </Button>
      ) : null}
      <NameDialog group={naming} onClose={() => setNaming(null)} />
      <Dialog
        role="alertdialog"
        size="sm"
        isOpen={forgetting}
        onOpenChange={setForgetting}
        title={t('photos.forgetTitle', 'Delete all face data?')}
        actions={
          <>
            <Button variant="ghost" onPress={() => setForgetting(false)}>
              {t('common.actions.cancel')}
            </Button>
            <Button
              variant="danger-solid"
              isPending={busy}
              onPress={() => void run(() => faceService.forgetAll()).then((ok) => ok && setForgetting(false))}
            >
              {t('photos.forget', 'Delete')}
            </Button>
          </>
        }
      >
        {t('photos.forgetBody', 'Every face found in your photos, and who it was, is deleted, and recognition is turned off. Photos and people’s records stay.')}
      </Dialog>
    </div>
  );
}

/** Two groups of faces that look alike: one person or two? */
function Question({ question, left }: { question: FaceQuestion; left: number }) {
  const { t } = useTranslation();
  const { run } = usePhotoChange();
  const { first, second } = question;
  const [a, b] = [useFace(first.cover_face_id), useFace(second.cover_face_id)];
  const name = (group: FaceGroup) => group.person?.name ?? t('photos.unnamed', 'No name yet');
  // The one with a name stays.
  const [kept, other] = first.person || !second.person ? [first, second] : [second, first];
  return (
    <Card as="section" aria-label={t('photos.sameTitle', 'Is this the same person?')}>
      <div className={styles.question}>
        <span className={styles.pair}>
          <Avatar size="lg" name={name(first)} src={a} />
          <Avatar size="lg" name={name(second)} src={b} />
        </span>
        <span className={styles.questionWords}>
          <strong>{t('photos.sameTitle', 'Is this the same person?')}</strong>
          <span className={styles.hint}>
            {[first.person?.name, second.person?.name].filter(Boolean).join(' · ')}{' '}
            {left > 1 ? t('photos.sameLeft', { count: left - 1, defaultValue: '{{count}} more like this' }) : null}
          </span>
        </span>
        <span className={styles.actions}>
          <Button onPress={() => void run(() => faceService.merge(kept.id, other.id))}>
            {t('photos.same', 'Same person')}
          </Button>
          <Button variant="ghost" onPress={() => void run(() => faceService.markDistinct(first.id, second.id))}>
            {t('photos.different', 'Different people')}
          </Button>
        </span>
      </div>
    </Card>
  );
}
