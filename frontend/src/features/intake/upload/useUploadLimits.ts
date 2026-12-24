import { useEffect, useState } from 'react';
import { documentService } from '../../../services/api';
import { DEFAULT_LIMITS, type UploadLimits } from './uploadConfig';

/** The file types and the size the server takes from this user. */
export function useUploadLimits(): UploadLimits {
  const [limits, setLimits] = useState(DEFAULT_LIMITS);
  useEffect(() => {
    let alive = true;
    documentService
      .uploadOptions()
      .then(({ data }) => {
        if (!alive || !data?.extensions?.length || !(data.max_file_size_mb > 0)) return;
        setLimits({ maxFileSizeMb: data.max_file_size_mb, extensions: data.extensions });
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);
  return limits;
}
