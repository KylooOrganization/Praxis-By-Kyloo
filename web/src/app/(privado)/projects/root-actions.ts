'use server';

import type { CreateProjectState } from '@/lib/projects/action-state';
import { validateProject } from '@/lib/projects/validation';
import { ApiError, type Project } from '@praxis/commons';
import { createServerApiClient, getSession } from '@praxis/commons/auth';
import { revalidatePath } from 'next/cache';

/**
 * Crea un proyecto en la organización activa.
 *
 * La organización llega del servidor por props del disparador, **resuelta** (no la cookie en
 * crudo), y la API comprueba que perteneces a ella antes de crear nada. Se confirma contra el
 * cuerpo de la respuesta y no contra el status.
 */
export async function createProjectAction(
  _prev: CreateProjectState,
  formData: FormData,
): Promise<CreateProjectState> {
  if (!(await getSession())) {
    return { error: 'Tu sesión ha caducado. Vuelve a iniciar sesión.', createdName: null };
  }

  const name = String(formData.get('name') ?? '').trim();
  const description = String(formData.get('description') ?? '').trim();
  const organizationId = String(formData.get('organizationId') ?? '').trim();

  const invalid = validateProject({ name, description });
  if (invalid) return { error: invalid, createdName: null };
  if (!organizationId) return { error: 'Elige una organización.', createdName: null };

  const api = createServerApiClient();

  let created: Project;
  try {
    created = await api.post<Project>('/projects', {
      organizationId,
      name,
      ...(description ? { description } : {}),
    });
  } catch (error) {
    return { error: describeProjectError(error), createdName: null };
  }

  if (!created?.id || created.name !== name) {
    return {
      error: 'El servidor respondió correctamente pero no guardó el proyecto.',
      createdName: null,
    };
  }

  /* Identidad opcional, **después** de crear: se aplica por la ruta de edición. Si falla no se
     tumba la creación —el proyecto ya existe—: se puede poner luego en su configuración. */
  const iconKey = String(formData.get('iconKey') ?? '').trim();
  const color = String(formData.get('color') ?? '').trim();
  if (iconKey) {
    await api.patch(`/projects/${created.id}`, { iconKey, color: color || null }).catch(() => null);
  }

  revalidatePath('/projects');
  return { error: null, createdName: created.name };
}

function describeProjectError(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.status >= 500) {
      return 'No se pudo crear el proyecto. Inténtalo de nuevo en un momento.';
    }
    return error.message;
  }
  return 'No se pudo crear el proyecto.';
}
