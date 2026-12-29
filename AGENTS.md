# Cómo se trabaja en Boopcap

## Para mergear un PR

Un PR se mergea solo cuando cumple todo esto:

1. El CI pasa en Mac y Windows para el commit exacto que se mergea.
2. Una revisión independiente usa las skills de Cortex que correspondan al cambio. `cortex-maintainer-review` y `cortex-evidence-auditor` van siempre. Revisa un modelo distinto del que escribió el código, y el PR dice cuál fue. Los hallazgos que bloquean se corrigen y se vuelven a revisar.
3. El PR tiene evidencia tangible, según `cortex-maintainer-delivery` y `cortex-pr-description`: comandos con su resultado y el SHA, y capturas de antes y después si cambia la interfaz. Lo que no se comprobó se dice.
4. Ninguna captura publicada muestra datos privados.

En una cadena de PR se mergea primero el padre. Después se revisa el diff propio del hijo y se repiten los chequeos afectados.
