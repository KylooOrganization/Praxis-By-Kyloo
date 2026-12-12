'use server';

import type { UpdateProfileState } from '@/lib/main/action-state';
import { validateProfile } from '@/lib/main/validation';
import { ApiError, type Presence, type UserProfile } from '@praxis/commons';
import { createServerApiClient, getSession } from '@praxis/commons/auth';
import { revalidatePath } from 'next/cache';

/**
 * Acciones de **tu cuenta**: nombre, presencia y borrado.
 *
 * ⚠️ Nunca reciben un id: la API actúa siempre sobre quien tiene la sesión (`/me`), así que
 * el cliente no tiene ocasión de proponer otro.
 */

function describir(error: unknown, porDefecto: string): string {
  if (error instanceof ApiError && error.status < 500) return error.message;
  return porDefecto;
}

/**
 * Cambia tu presencia.
 *
 * Devuelve el valor **confirmado por el servidor**, que es lo que pinta el conmutador: si el
 * guardado falla, el punto vuelve a decir la verdad en vez de la intención.
 */
export async function setPresenceAction(presence: Presence): Promise<string | null> {
  if (!(await getSession())) return null;
  try {
    const actualizado = await createServerApiClient().patch<UserProfile>('/me', { presence });
    revalidatePath('/', 'layout');
    return actualizado.presence ?? null;
  } catch {
    return null;
  }
}

/** Guarda tu nombre. */
export async function updateProfileAction(
  _prevState: UpdateProfileState,
  formData: FormData,
): Promise<UpdateProfileState> {
  if (!(await getSession())) {
    return { error: 'Tu sesión ha caducado. Vuelve a iniciar sesión.', savedName: null };
  }

  const name = String(formData.get('name') ?? '').trim();
  const invalid = validateProfile({ name });
  if (invalid) return { error: invalid, savedName: null };

  try {
    const actualizado = await createServerApiClient().patch<UserProfile>('/me', { name });
    // La confirmación real: que el servidor devuelva lo que mandamos.
    if (actualizado.name !== name) {
      return { error: 'El servidor no guardó los cambios. Inténtalo de nuevo.', savedName: null };
    }
  } catch (error) {
    return { error: describir(error, 'No se pudo guardar tu perfil.'), savedName: null };
  }

  revalidatePath('/', 'layout');
  return { error: null, savedName: name };
}

/**
 * Borra tu cuenta, tras escribir el correo exacto. Lo que no tiene vuelta atrás no puede
 * borrarse con un clic de más.
 *
 * El correo se lee **del servidor**, no del formulario: compararlo con otro campo del propio
 * formulario no comprobaría nada. Quien cierra la sesión después es el componente.
 */
export async function deleteAccountAction(confirmacion: string): Promise<{ error: string | null }> {
  const session = await getSession();
  if (!session) return { error: 'Tu sesión ha caducado.' };

  if (confirmacion.trim().toLowerCase() !== session.profile.email.toLowerCase()) {
    return { error: 'El correo no coincide con el de esta cuenta.' };
  }

  try {
    await createServerApiClient().delete('/me');
  } catch (error) {
    return { error: describir(error, 'No se pudo eliminar la cuenta.') };
  }
  return { error: null };
}
