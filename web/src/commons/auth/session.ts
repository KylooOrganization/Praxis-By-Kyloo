import { cache } from 'react';
import { redirect } from 'next/navigation';
import type { UserProfile } from '../api/domain';
import { ApiError } from '../api/envelope';
import { createServerApiClient } from './server-client';

/** Quien tiene la sesión abierta. */
export interface Session {
  userId: string;
  profile: UserProfile;
}

/**
 * La sesión, o `null` si no hay cookie o la API ya no la reconoce (caducada o revocada).
 *
 * La sesión vive en el servidor (una fila en `sessions`), así que la única forma de saber
 * si sigue viva es preguntar. `cache` de React la comparte entre el layout y las páginas de
 * una misma petición: una sola llamada a `/me` por render.
 *
 * Solo desde Server Components, layouts y route handlers.
 */
export const getSession = cache(async (): Promise<Session | null> => {
  try {
    const profile = await createServerApiClient().get<UserProfile>('/me');
    return { userId: profile.id, profile };
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) return null;
    throw error;
  }
});

/** Igual que `getSession`, pero manda al login si no hay sesión. */
export async function requireSession(): Promise<Session> {
  const session = await getSession();
  if (!session) redirect('/auth/expired');
  return session;
}

/** ¿Hay una sesión viva? */
export async function isAuthenticated(): Promise<boolean> {
  return (await getSession()) !== null;
}
