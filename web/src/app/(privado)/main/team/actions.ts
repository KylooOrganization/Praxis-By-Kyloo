'use server';

import type {
  CrearOrganizacionState,
  InvitarMiembroState,
  OrganizacionState,
} from '@/lib/main/action-state';
import { ApiError } from '@praxis/commons';
import { createServerApiClient, getSession } from '@praxis/commons/auth';
import { revalidatePath } from 'next/cache';

/**
 * Las escrituras del portal de una organización.
 *
 * Aquí se valida lo que se puede validar sin salir del navegador, porque el mensaje llega antes
 * y señala el campo. Lo que decide de verdad es la API: quién puede qué dentro de la organización
 * lo sabe ella, y un miembro que fuerce una acción recibe un 403 aunque la pantalla se la haya
 * enseñado. Se confirma contra el cuerpo de la respuesta, no contra el status.
 */

const SESION_CADUCADA = 'Tu sesión ha caducado. Vuelve a iniciar sesión.';

async function sesionViva(): Promise<boolean> {
  return (await getSession()) !== null;
}

function mensaje(error: unknown, porDefecto: string): string {
  return error instanceof ApiError && error.status < 500 ? error.message : porDefecto;
}

export async function crearOrganizacionAction(
  _prev: CrearOrganizacionState,
  formData: FormData,
): Promise<CrearOrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, creada: null };

  const name = String(formData.get('name') ?? '').trim();
  if (name.length < 2) return { error: 'Ponle un nombre de al menos dos letras.', creada: null };

  try {
    const creada = await createServerApiClient().post<{ id: string }>('/organizations', { name });
    if (!creada?.id) return { error: 'El servidor no devolvió la organización.', creada: null };
    revalidatePath('/', 'layout');
    return { error: null, creada: creada.id };
  } catch (error) {
    return { error: mensaje(error, 'No se pudo crear la organización.'), creada: null };
  }
}

/**
 * Invita a alguien por correo: la API manda el mensaje **y** devuelve el enlace.
 *
 * ⚠️ Las dos cosas, y no una: un correo se pierde en no deseados el día que hay que enseñarlo, y
 * el token en claro solo existe en esta respuesta (en la base queda su hash).
 */
export async function invitarMiembroAction(
  _prev: InvitarMiembroState,
  formData: FormData,
): Promise<InvitarMiembroState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, enlace: null, email: null };

  const organizationId = String(formData.get('organizationId') ?? '');
  const email = String(formData.get('email') ?? '')
    .trim()
    .toLowerCase();
  const role = String(formData.get('role') ?? 'member');

  if (!email.includes('@')) {
    return { error: 'Escribe una dirección de correo válida.', enlace: null, email: null };
  }

  try {
    const invitacion = await createServerApiClient().post<{ link?: string; added: boolean }>(
      `/organizations/${organizationId}/invitations`,
      { email, organizationRole: role === 'admin' ? 'admin' : 'member' },
    );
    if (!invitacion?.link) {
      return { error: 'El servidor no devolvió el enlace.', enlace: null, email: null };
    }
    revalidatePath('/main/team');
    return { error: null, enlace: invitacion.link, email, correoEnviado: true };
  } catch (error) {
    return { error: mensaje(error, 'No se pudo enviar la invitación.'), enlace: null, email: null };
  }
}

export async function retirarInvitacionAction(
  _prev: OrganizacionState,
  formData: FormData,
): Promise<OrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, done: null };
  const invitationId = String(formData.get('invitationId') ?? '');
  try {
    await createServerApiClient().delete(`/invitations/${invitationId}`);
  } catch (error) {
    return { error: mensaje(error, 'No se pudo retirar la invitación.'), done: null };
  }
  revalidatePath('/main/team');
  return { error: null, done: 'retirada' };
}

export async function quitarMiembroAction(
  _prev: OrganizacionState,
  formData: FormData,
): Promise<OrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, done: null };

  const organizationId = String(formData.get('organizationId') ?? '');
  const userId = String(formData.get('userId') ?? '');
  try {
    await createServerApiClient().delete(`/organizations/${organizationId}/members/${userId}`);
  } catch (error) {
    return { error: mensaje(error, 'No se pudo quitar a esa persona.'), done: null };
  }
  revalidatePath('/main/team');
  return { error: null, done: 'quitado' };
}

/** Cambia el papel (`admin` o `member`) y/o el interruptor «ve todos los proyectos». */
export async function cambiarMiembroAction(
  _prev: OrganizacionState,
  formData: FormData,
): Promise<OrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, done: null };

  const organizationId = String(formData.get('organizationId') ?? '');
  const userId = String(formData.get('userId') ?? '');
  const role = formData.get('role');
  const sees = formData.get('seesAllProjects');

  const cuerpo: { role?: string; seesAllProjects?: boolean } = {};
  if (typeof role === 'string' && role) cuerpo.role = role;
  if (typeof sees === 'string' && sees) cuerpo.seesAllProjects = sees === 'true';

  try {
    await createServerApiClient().patch(
      `/organizations/${organizationId}/members/${userId}`,
      cuerpo,
    );
  } catch (error) {
    return { error: mensaje(error, 'No se pudo guardar el cambio.'), done: null };
  }
  revalidatePath('/main/team');
  revalidatePath('/projects');
  return { error: null, done: 'guardado' };
}

export async function guardarIdentidadOrgAction(
  _prev: OrganizacionState,
  formData: FormData,
): Promise<OrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, done: null };

  const organizationId = String(formData.get('organizationId') ?? '');
  const name = String(formData.get('name') ?? '').trim();
  const iconKey = String(formData.get('iconKey') ?? '').trim();
  const color = String(formData.get('color') ?? '').trim();

  if (name.length < 2) return { error: 'El nombre debe tener al menos dos letras.', done: null };

  try {
    const org = await createServerApiClient().patch<{ name: string }>(
      `/organizations/${organizationId}`,
      { name, iconKey: iconKey || null, color: iconKey ? color || null : null },
    );
    if (org?.name !== name) {
      return { error: 'El servidor no guardó los cambios. Inténtalo de nuevo.', done: null };
    }
  } catch (error) {
    return { error: mensaje(error, 'No se pudo guardar la organización.'), done: null };
  }

  revalidatePath('/', 'layout');
  return { error: null, done: 'guardado' };
}

/**
 * Sube la imagen de la organización (`POST /organizations/:id/image`, multipart).
 * Devuelve la `imageUrl` que confirmó el servidor. Solo quien la administra.
 */
export async function subirImagenOrgAction(
  formData: FormData,
): Promise<{ error: string | null; imageUrl: string | null }> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, imageUrl: null };

  const organizationId = String(formData.get('organizationId') ?? '');
  const file = formData.get('file');
  if (!organizationId || !(file instanceof File) || file.size === 0) {
    return { error: 'No llegó ninguna imagen.', imageUrl: null };
  }

  const envio = new FormData();
  envio.append('file', file);

  try {
    const res = await createServerApiClient().postForm<{ imageUrl: string | null }>(
      `/organizations/${organizationId}/image`,
      envio,
    );
    if (!res?.imageUrl) return { error: 'El servidor no guardó la imagen.', imageUrl: null };
    revalidatePath('/', 'layout');
    return { error: null, imageUrl: res.imageUrl };
  } catch (error) {
    return { error: mensaje(error, 'No se pudo subir la imagen.'), imageUrl: null };
  }
}

/** Quita la imagen de la organización: vuelve a su icono o monograma. */
export async function quitarImagenOrgAction(
  organizationId: string,
): Promise<{ error: string | null }> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA };

  try {
    await createServerApiClient().delete(`/organizations/${organizationId}/image`);
    revalidatePath('/', 'layout');
    return { error: null };
  } catch (error) {
    return { error: mensaje(error, 'No se pudo quitar la imagen.') };
  }
}

/** Acepta la invitación con el token del enlace. La comprobación de a quién iba la hace la API. */
export async function aceptarInvitacionAction(
  _prev: OrganizacionState,
  formData: FormData,
): Promise<OrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, done: null };

  const token = String(formData.get('token') ?? '').trim();
  if (token.length < 20) return { error: 'Ese enlace no parece completo.', done: null };

  try {
    const res = await createServerApiClient().post<{ organizationId: string }>(
      `/invitations/accept/${token}`,
    );
    if (!res?.organizationId) {
      return { error: 'El servidor no confirmó la entrada.', done: null };
    }
    revalidatePath('/', 'layout');
    return { error: null, done: res.organizationId };
  } catch (error) {
    return { error: mensaje(error, 'No se pudo aceptar la invitación.'), done: null };
  }
}

export async function eliminarOrganizacionAction(
  _prev: OrganizacionState,
  formData: FormData,
): Promise<OrganizacionState> {
  if (!(await sesionViva())) return { error: SESION_CADUCADA, done: null };

  const organizationId = String(formData.get('organizationId') ?? '');
  const confirmacion = String(formData.get('confirmacion') ?? '').trim();
  const api = createServerApiClient();

  try {
    const organizacion = await api.get<{ name: string }>(`/organizations/${organizationId}`);
    if (!organizacion.name || confirmacion !== organizacion.name.trim()) {
      return { error: 'El nombre no coincide: no se eliminó nada.', done: null };
    }
    await api.delete(`/organizations/${organizationId}`);
  } catch (error) {
    return { error: mensaje(error, 'No se pudo eliminar la organización.'), done: null };
  }

  revalidatePath('/', 'layout');
  return { error: null, done: 'eliminada' };
}
