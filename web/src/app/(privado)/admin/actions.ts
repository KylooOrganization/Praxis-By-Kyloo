'use server';

import type { AdminUserState } from '@/lib/admin/action-state';
import { ApiError } from '@praxis/commons';
import { createServerApiClient, getSession } from '@praxis/commons/auth';
import { revalidatePath } from 'next/cache';

const SIN_SESION: AdminUserState = {
  error: 'Tu sesión ha caducado. Vuelve a iniciar sesión.',
  done: null,
};

/** Suspende o reactiva una cuenta. `status` llega como `SUSPENDED` o `ACTIVE`. */
export async function setUserStatusAction(
  _prev: AdminUserState,
  formData: FormData,
): Promise<AdminUserState> {
  if (!(await getSession())) return SIN_SESION;
  const userId = String(formData.get('userId') ?? '');
  const status = String(formData.get('status') ?? '');
  if (status !== 'SUSPENDED' && status !== 'ACTIVE') {
    return { error: 'Ese estado no existe.', done: null };
  }
  try {
    await createServerApiClient().patch(`/admin/users/${userId}`, {
      suspended: status === 'SUSPENDED',
    });
  } catch (error) {
    return { error: describeError(error), done: null };
  }
  revalidatePath('/admin');
  return { error: null, done: status };
}

/** Da o quita el rol de administración. `role` llega como `ADMIN` o `USER`. */
export async function setUserRoleAction(
  _prev: AdminUserState,
  formData: FormData,
): Promise<AdminUserState> {
  if (!(await getSession())) return SIN_SESION;
  const userId = String(formData.get('userId') ?? '');
  const role = String(formData.get('role') ?? '');
  if (role !== 'ADMIN' && role !== 'USER') return { error: 'Ese rol no existe.', done: null };
  try {
    await createServerApiClient().patch(`/admin/users/${userId}`, { isAdmin: role === 'ADMIN' });
  } catch (error) {
    return { error: describeError(error), done: null };
  }
  revalidatePath('/admin');
  return { error: null, done: role };
}

/** Borra una cuenta. Hay que escribir su etiqueta tal cual para confirmar. */
export async function deleteUserAction(
  _prev: AdminUserState,
  formData: FormData,
): Promise<AdminUserState> {
  if (!(await getSession())) return SIN_SESION;
  const userId = String(formData.get('userId') ?? '');
  const etiqueta = String(formData.get('userLabel') ?? '');
  const confirmacion = String(formData.get('confirmacion') ?? '');
  if (confirmacion.trim() !== etiqueta.trim()) {
    return { error: 'El nombre no coincide. Escríbelo tal cual para confirmar.', done: null };
  }
  try {
    await createServerApiClient().delete(`/admin/users/${userId}`);
  } catch (error) {
    return { error: describeError(error), done: null };
  }
  revalidatePath('/admin');
  return { error: null, done: userId };
}

/** Borra una organización con todo lo que contiene. */
export async function deleteOrganizationAction(
  _prev: AdminUserState,
  formData: FormData,
): Promise<AdminUserState> {
  if (!(await getSession())) return SIN_SESION;
  const organizationId = String(formData.get('organizationId') ?? '');
  const etiqueta = String(formData.get('organizationLabel') ?? '');
  const confirmacion = String(formData.get('confirmacion') ?? '');
  if (confirmacion.trim() !== etiqueta.trim()) {
    return { error: 'El nombre no coincide. Escríbelo tal cual para confirmar.', done: null };
  }
  try {
    await createServerApiClient().delete(`/admin/organizations/${organizationId}`);
  } catch (error) {
    return { error: describeError(error), done: null };
  }
  revalidatePath('/admin/organizations');
  return { error: null, done: organizationId };
}

function describeError(error: unknown): string {
  if (error instanceof ApiError && error.message) return error.message;
  return 'No se pudo aplicar el cambio. Vuelve a intentarlo.';
}
