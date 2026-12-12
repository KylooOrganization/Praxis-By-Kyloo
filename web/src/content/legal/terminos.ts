import type { Articulo } from '@/content/ayuda/tipos';
import { ENTIDAD } from './entidad';

const { responsable, marca, correoSoporte, correoPrivacidad, pais, actualizado } = ENTIDAD;

/**
 * Términos y condiciones de uso de Praxis.
 *
 * Escritos **sobre lo que el producto hace de verdad**: organizaciones con
 * propietario, administradores y miembros; proyectos con sus cuatro roles;
 * invitaciones; documentos con versiones y enlace compartible; chat; avisos;
 * inicio de sesión solo con Kyloo Accounts o Google; y tokens personales de MCP.
 * Praxis **no** tiene planes de pago, asistente de IA ni automatizaciones: si
 * alguna vuelve, se escribe aquí en el mismo commit que la añade.
 */
export const TERMINOS: Articulo = {
  slug: 'terminos',
  titulo: 'Términos y condiciones',
  resumen: `Las reglas de uso de ${marca}. Última actualización: ${actualizado}.`,
  categoria: 'Legal',
  bloques: [
    {
      tipo: 'p',
      texto: `Lee esto con calma. Al iniciar sesión o usar ${marca} aceptas estos términos y el [aviso de privacidad](/privacidad). Si no estás de acuerdo, no uses el servicio.`,
    },

    { tipo: 'h2', texto: '1. Quiénes somos y qué es Praxis' },
    {
      tipo: 'p',
      texto: `${marca} es un servicio web de gestión de proyectos para equipos: organizaciones, proyectos, espacios, tableros Kanban con sprints opcionales, tareas, documentos, chat y avisos. Lo opera ${responsable} («${marca}», «nosotros»).`,
    },
    {
      tipo: 'p',
      texto:
        'Estos términos son el contrato entre tú y nosotros. Si usas Praxis en nombre de una empresa o equipo, declaras que tienes autoridad para obligarlos, y «tú» incluye a esa organización.',
    },

    { tipo: 'h2', texto: '2. Quién puede usarlo' },
    {
      tipo: 'lista',
      items: [
        'Debes tener **18 años cumplidos** o la mayoría de edad en tu país, y capacidad legal para contratar. Praxis no está dirigido a menores: si descubrimos una cuenta de un menor, la cerramos.',
        'No puedes usar el servicio si una autoridad competente te lo ha prohibido, ni para actividades ilícitas.',
        'Debes darnos datos verdaderos y mantenerlos al día, en especial un **correo que controles**.',
      ],
    },

    { tipo: 'h2', texto: '3. Tu cuenta y su seguridad' },
    {
      tipo: 'lista',
      items: [
        'Para entrar a Praxis usas tu **cuenta de Kyloo** (Kyloo Accounts) o tu **cuenta de Google**. **Praxis no tiene contraseñas propias**: tus credenciales las custodia el proveedor con el que entras; nosotros guardamos tu perfil, tus roles y tu contenido.',
        'Eres responsable de lo que ocurra con tu sesión y con tus **tokens personales** de integración. No los compartas; si sospechas que alguien los tiene, revócalos desde Integraciones y cambia la contraseña de tu cuenta en el proveedor.',
        'Una persona, una cuenta. No vendas, prestes ni transfieras tu cuenta.',
        'Hay un tope de **tres organizaciones propias por persona**, la personal incluida.',
        `Avísanos de inmediato a ${correoSoporte} si detectas un uso no autorizado. No respondemos por pérdidas causadas por no haber protegido tu cuenta.`,
      ],
    },

    { tipo: 'h2', texto: '4. Organizaciones, proyectos y roles' },
    {
      tipo: 'p',
      texto:
        'Todo en Praxis cuelga de una **organización**, y cada proyecto pertenece a una. En la organización hay tres papeles: **propietario**, **administrador** y **miembro**. Quien la administra decide quién entra y con qué papel.',
    },
    {
      tipo: 'lista',
      items: [
        '**Propietarios y administradores** ven todos los proyectos de la organización, gestionan a sus miembros y proyectos y, en el caso del propietario, pueden eliminarla.',
        '**Cada miembro** ve o todos los proyectos de la organización o solo aquellos a los que pertenece, según lo que quien administra haya decidido para esa persona.',
        'Dentro de un proyecto hay cuatro roles: **administrador, editor, comentarista y lector**. Cada uno limita lo que puedes crear, editar, comentar o borrar.',
        '**Invitaciones.** Si la persona ya está en la organización, se le añade al proyecto directamente. Si no, recibe una invitación por correo o por enlace que caduca. Quien acepta se une con el rol indicado.',
        '**Lo que publicas en un espacio compartido —tareas, comentarios, chat, documentos, archivos— es visible para quienes tengan acceso a él.** Antes de escribir algo, piensa en quién lo va a leer.',
        'Los chats privados son entre personas que comparten organización. Siguen siendo contenido alojado en nuestros servidores: ver el aviso de privacidad.',
      ],
    },

    { tipo: 'h2', texto: '5. Costo del servicio' },
    {
      tipo: 'p',
      texto: `Hoy ${marca} se ofrece **sin cobro y sin planes de pago**. Si algún día introducimos funciones de pago, te lo diremos antes de que cualquier cobro sea posible y no se te cobrará nada sin tu consentimiento expreso. Podemos fijar topes razonables de uso para proteger el servicio (por ejemplo, tamaño de archivos o frecuencia de peticiones).`,
    },

    { tipo: 'h2', texto: '6. Tu contenido' },
    {
      tipo: 'lista',
      items: [
        '**Es tuyo.** Praxis no reclama la propiedad de nada de lo que subes o escribes.',
        'Nos das una licencia limitada, mundial y no exclusiva para **alojar, copiar, procesar y mostrar** tu contenido solo lo necesario para prestarte el servicio: guardarlo, sincronizarlo, enviarlo en vivo a quienes lo ven y mostrarlo a quienes tú o tu organización autorizan.',
        'Garantizas que tienes derecho a subirlo y que no infringe derechos de nadie ni la ley.',
        'Eres responsable de conservar tus propias copias. **No hacemos copias de seguridad programadas por persona** y no garantizamos recuperar un elemento que se borró.',
      ],
    },

    { tipo: 'h2', texto: '7. Uso aceptable' },
    { tipo: 'p', texto: 'No puedes usar Praxis para:' },
    {
      tipo: 'lista',
      items: [
        'Subir o difundir contenido ilegal, que infrinja derechos de autor o de privacidad, difamatorio, que incite al odio o a la violencia, o que explote a menores.',
        'Enviar spam, malware o contenido engañoso (phishing), ni acosar a otras personas.',
        'Intentar acceder a cuentas, proyectos u organizaciones ajenos, saltarte permisos o controles de seguridad, o probar vulnerabilidades sin nuestra autorización por escrito.',
        'Hacer ingeniería inversa del servicio, o interferir con su funcionamiento (ataques de denegación de servicio, extracción masiva).',
        'Revender el acceso o usar el servicio para construir un producto que compita con él.',
      ],
    },
    {
      tipo: 'p',
      texto:
        'Si lo incumples podemos retirar el contenido, suspender la cuenta o la organización, y notificar a las autoridades cuando corresponda.',
    },

    { tipo: 'h2', texto: '8. Documentos, enlaces compartidos y chat' },
    {
      tipo: 'lista',
      items: [
        'Los documentos se guardan **con control de versiones**: cada guardado crea una versión y puedes volver a una anterior. No hay edición simultánea en el mismo texto: si dos personas guardan a la vez, Praxis avisa del conflicto para que no se pise el trabajo de nadie.',
        'Un documento puede compartirse **por enlace**: quien tenga el enlace puede abrirlo, y editarlo si así lo configuraste. Compártelo solo con quien debas; desactivar el enlace corta el acceso futuro, pero no deshace lo que alguien ya copió.',
        'Los mensajes del chat y los archivos adjuntos se almacenan en nuestra infraestructura y los ven quienes participan en esa conversación.',
      ],
    },

    { tipo: 'h2', texto: '9. Integraciones y MCP' },
    {
      tipo: 'lista',
      items: [
        'Praxis ofrece un servidor **MCP** para conectar un agente de IA de tu elección (Claude, Cursor, Codex u otro). Un **token personal** actúa **con tus permisos y a tu nombre**: lo que haga el agente que lo usa —incluidas escrituras y borrados, según los alcances que le concedas— lo haces tú a efectos de estos términos.',
        'Concede solo los alcances que necesites. Un agente que lea contenido con instrucciones escondidas podría seguirlas.',
        'Los propietarios y administradores de una organización pueden desactivar las integraciones; si lo hacen, los tokens de esa organización dejan de funcionar.',
        'El agente y su proveedor son servicios de terceros: se rigen por sus propios términos. No respondemos por lo que hagan con los datos que les envíes.',
      ],
    },

    { tipo: 'h2', texto: '10. Propiedad intelectual de Praxis' },
    {
      tipo: 'p',
      texto: `El servicio, su diseño, su nombre y sus marcas (${marca}, Kyloo y sus logotipos) son de ${responsable} o de sus licenciantes. Te damos una licencia personal, limitada, revocable e intransferible para usarlo según estos términos. Los componentes de código abierto que incluye se rigen por sus propias licencias. Si nos mandas ideas o sugerencias, podemos usarlas sin obligación hacia ti.`,
    },

    { tipo: 'h2', texto: '11. Disponibilidad y cambios del servicio' },
    {
      tipo: 'p',
      texto:
        'Trabajamos para que el servicio esté disponible, pero **no prometemos disponibilidad ininterrumpida**: puede haber mantenimientos, fallos o interrupciones de proveedores de infraestructura. Podemos añadir, cambiar o retirar funciones. Algunas pueden estar en fase beta y funcionar con menos garantías.',
    },

    { tipo: 'h2', texto: '12. Suspensión y terminación' },
    {
      tipo: 'lista',
      items: [
        '**Tú** puedes dejar de usar Praxis y **eliminar tu cuenta** cuando quieras desde tu perfil. Es definitivo. ⚠️ **Al eliminar tu cuenta se eliminan también las organizaciones de las que eres propietario, con sus proyectos y contenido**, aunque haya otras personas dentro. Antes de hacerlo, traspasa o exporta lo que tu equipo necesite.',
        '**Nosotros** podemos suspender o cerrar una cuenta o una organización si incumples estos términos, si hay un riesgo para la seguridad o para otras personas, o si lo exige una autoridad. Una cuenta suspendida no puede iniciar sesión.',
        'Al terminar, tu derecho de uso acaba. Conservamos o borramos los datos como explica el aviso de privacidad. Las cláusulas que por su naturaleza deban sobrevivir (propiedad, límites de responsabilidad, ley aplicable) seguirán vigentes.',
      ],
    },

    { tipo: 'h2', texto: '13. Sin garantías' },
    {
      tipo: 'p',
      texto:
        'En la máxima medida que permita la ley, el servicio se ofrece **«tal cual» y «según disponibilidad»**, sin garantías de ningún tipo, expresas o implícitas: idoneidad para un fin concreto, ausencia de errores o compatibilidad con tus procesos. Esto no limita derechos irrenunciables que la ley te dé como consumidor.',
    },

    { tipo: 'h2', texto: '14. Limitación de responsabilidad' },
    {
      tipo: 'lista',
      items: [
        `En la máxima medida que permita la ley, ${responsable} no responde de daños indirectos, incidentales, especiales o consecuentes: pérdida de beneficios, de oportunidades, de reputación o de datos, ni de interrupciones del negocio.`,
        'Como el servicio no tiene costo, **nuestra responsabilidad total** frente a ti por cualquier reclamación relacionada con él se limita a 1.000 pesos mexicanos.',
        'Nada de esto excluye la responsabilidad que no pueda excluirse por ley (dolo, o la que corresponda por normas de protección al consumidor).',
        'No respondemos de lo que decidan o hagan otros miembros de tu organización, de lo que haga un agente conectado con tu token, ni de contenidos de terceros.',
      ],
    },

    { tipo: 'h2', texto: '15. Indemnización' },
    {
      tipo: 'p',
      texto: `Te comprometes a mantener indemne a ${responsable} frente a reclamaciones, daños y gastos razonables (incluidos honorarios de abogados) derivados de tu contenido, de tu uso del servicio en contra de estos términos o de la violación de derechos de terceros.`,
    },

    { tipo: 'h2', texto: '16. Datos personales' },
    {
      tipo: 'p',
      texto:
        'Cómo tratamos los datos personales está en el [aviso de privacidad](/privacidad), que forma parte de estos términos. Si tu organización guarda en Praxis datos personales de terceros (clientes, colaboradores), ella es responsable de contar con las bases legales y avisos necesarios; nosotros los tratamos por cuenta suya para prestarle el servicio.',
    },

    { tipo: 'h2', texto: '17. Cambios a estos términos' },
    {
      tipo: 'p',
      texto:
        'Podemos actualizarlos. Si el cambio es importante te avisaremos dentro de la aplicación o por correo **antes** de que entre en vigor. Seguir usando el servicio después significa que lo aceptas; si no estás de acuerdo, puedes eliminar tu cuenta. La fecha de la última revisión está al inicio.',
    },

    { tipo: 'h2', texto: '18. Ley aplicable y jurisdicción' },
    {
      tipo: 'p',
      texto: `Estos términos se rigen por las leyes de ${pais}. Para cualquier controversia, las partes se someten a los tribunales competentes de ${pais}, salvo que la ley de protección al consumidor te otorgue el derecho de acudir a la autoridad de tu domicilio. Antes de litigar, escríbenos: casi todo se resuelve hablando.`,
    },

    { tipo: 'h2', texto: '19. Disposiciones generales' },
    {
      tipo: 'lista',
      items: [
        '**Acuerdo completo.** Estos términos y el aviso de privacidad son todo lo acordado sobre el servicio y sustituyen acuerdos previos.',
        '**Divisibilidad.** Si una cláusula resulta inválida, el resto sigue vigente.',
        '**No renuncia.** No ejercer un derecho no es renunciar a él.',
        '**Cesión.** No puedes ceder tus derechos sin nuestro permiso; nosotros podemos hacerlo en una fusión, adquisición o venta del servicio.',
        '**Fuerza mayor.** No respondemos de incumplimientos causados por hechos fuera de nuestro control razonable: fallos de proveedores de nube o de red, desastres naturales, actos de autoridad.',
        '**Comunicaciones.** Podemos notificarte por correo o dentro de la aplicación. Mantén tu correo al día.',
      ],
    },

    { tipo: 'h2', texto: '20. Contacto' },
    {
      tipo: 'p',
      texto: `Dudas sobre estos términos: ${correoSoporte}. Asuntos de datos personales: ${correoPrivacidad}.`,
    },
  ],
};
