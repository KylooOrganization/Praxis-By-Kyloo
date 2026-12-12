import {
  ConectarCliente,
  type ConnectPreview,
} from '@/components/organisms/Integrations/ConectarCliente';
import { AppHeader } from '@praxis/commons';
import { ApiError } from '@praxis/commons';
import { createServerApiClient } from '@praxis/commons/auth';
import type { Metadata } from 'next';

export const metadata: Metadata = { title: 'Conectar un agente' };

const FALLOS: Record<string, string> = {
  ACCOUNT_MISMATCH:
    'Este enlace es de otra cuenta de Kyloo. Cierra sesión y vuelve a entrar con la cuenta que usaste al conectar.',
  INVALID_CONNECT_TOKEN: 'El enlace caducó (dura 5 minutos). Vuelve a conectar desde tu agente.',
};

/**
 * A donde Kyloo manda a la persona entre el login y el consentimiento de un agente de IA
 * (`connectUrl`). El token que trae lo firma Kyloo y dura 5 minutos; aquí se verifica en el servidor
 * y solo se enseña si pertenece a la persona que tiene la sesión abierta.
 *
 * Cuelga de `(privado)`: quien llegue sin sesión pasa antes por el login y vuelve aquí.
 */
export default async function ConnectPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;
  let preview: ConnectPreview | null = null;
  let fallo: string | null = token ? null : 'Este enlace está incompleto. Vuelve a conectar desde tu agente.';

  if (token) {
    try {
      preview = await createServerApiClient().get<ConnectPreview>(
        `/mcp/connect/preview?token=${encodeURIComponent(token)}`,
      );
    } catch (error) {
      const code = error instanceof ApiError ? error.code : '';
      fallo = FALLOS[code] ?? 'No se pudo preparar la conexión. Vuelve a intentarlo desde tu agente.';
    }
  }

  return (
    <AppHeader title="Conectar un agente">
      {token && preview ? (
        <ConectarCliente token={token} preview={preview} />
      ) : (
        <div className="mx-auto flex w-full max-w-2xl flex-col gap-2">
          <h2 className="font-sans font-semibold text-2xl leading-tight text-text-primary">
            No se pudo conectar
          </h2>
          <p className="max-w-xl font-sans text-base text-text-secondary">{fallo}</p>
        </div>
      )}
    </AppHeader>
  );
}
