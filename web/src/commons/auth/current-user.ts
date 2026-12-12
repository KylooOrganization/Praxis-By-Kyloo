import type { UserProfile } from '../api/domain';
import { requireSession } from './session';

export interface CurrentUser {
  userId: string;
  profile: UserProfile;
}

/** El usuario identificado, tal como lo necesita el área privada. */
export async function loadCurrentUser(): Promise<CurrentUser> {
  const { userId, profile } = await requireSession();
  return { userId, profile };
}
