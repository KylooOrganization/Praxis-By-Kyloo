import { McpIntegration } from '@/components/organisms/Integrations';
import type { McpConnectionView, PersonalTokenView } from '@/lib/main/integrations';
import { AppHeader } from '@praxis/commons';
import { createServerApiClient, loadPrivateChrome } from '@praxis/commons/auth';
import type { Metadata } from 'next';
import { headers } from 'next/headers';

export const metadata: Metadata = { title: 'Integraciones' };

interface OrganizationSummary {
  id: string;
  name: string;
  role: 'owner' | 'admin' | 'member';
  mcpEnabled: boolean;
}

/**
 * Integraciones: una sola columna, en el orden en que se hace.
 *
 * Son **personales dentro de la organización activa**: cada persona gestiona sus tokens; la
 * organización decide si se permiten.
 */
export default async function IntegrationsPage() {
  const { organizacionActivaId: organizationId } = await loadPrivateChrome();
  const api = createServerApiClient();

  const [organizacion, tokens, conexiones] = organizationId
    ? await Promise.all([
        api.get<OrganizationSummary>(`/organizations/${organizationId}`).catch(() => null),
        api.get<PersonalTokenView[]>('/me/tokens').catch(() => null),
        api.get<McpConnectionView[]>('/me/mcp-connections').catch(() => null),
      ])
    : [null, null, null];

  const cabecera = (
    <header className="flex flex-col gap-2 pb-8">
      <h1 className="font-sans text-3xl font-semibold tracking-tight text-text-primary">
        Integraciones
      </h1>
      <p className="max-w-xl font-sans text-sm text-text-secondary">
        Conecta Claude, ChatGPT, Cursor o Codex a Praxis iniciando sesión con tu cuenta de Kyloo.
      </p>
    </header>
  );

  if (!organizationId || !organizacion) {
    return (
      <AppHeader title="Integraciones">
        <div className="mx-auto flex w-full max-w-3xl flex-col pb-16">
          {cabecera}
          <p className="border-t border-border pt-6 font-sans text-sm text-text-secondary">
            No se pudo cargar la organización activa.
          </p>
        </div>
      </AppHeader>
    );
  }

  const mcpAllowed = organizacion.mcpEnabled;
  const canManageOrganization = organizacion.role === 'owner' || organizacion.role === 'admin';
  const conectados = (conexiones ?? []).filter((c) => c.organizationId === organizationId);
  const propios = (tokens ?? []).filter((token) => token.organizationId === organizationId);

  /* La dirección pública sale de la propia petición: es la de la aplicación web, que es por
     donde entra el agente. Sin variable de entorno que olvidar. */
  const cabeceras = await headers();
  const host = cabeceras.get('x-forwarded-host') ?? cabeceras.get('host') ?? 'localhost:4100';
  const protocolo =
    cabeceras.get('x-forwarded-proto') ?? (host.startsWith('localhost') ? 'http' : 'https');
  const endpoint = `${protocolo}://${host}/api/mcp`;

  return (
    <AppHeader title="Integraciones">
      <div className="mx-auto flex w-full max-w-3xl flex-col pb-16">
        {cabecera}

        <McpIntegration
          organizationId={organizationId}
          organizationName={organizacion.name}
          mcpAllowed={mcpAllowed}
          canManageOrganization={canManageOrganization}
          tokens={propios}
          connections={conectados}
          endpoint={endpoint}
        />
      </div>
    </AppHeader>
  );
}
