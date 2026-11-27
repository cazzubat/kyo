# Kyo

Interface e funcionalidades próprias em Rust para o motor Ladybird, com os fontes originais preservados. Destino: Linux x86_64, primeiro CachyOS/Arch. O alpha ainda não está pronto.

O fork está em https://github.com/cazzubat/kyo. O motor está fixado na release oficial `2026.48.0`, commit registrado em `UPSTREAM_COMMIT`. A dependência LibIPC Rust está fixada separadamente em `830fbef69775299be78de87a2fe9dc99faed0442`, que adiciona transporte Linux; o arquivo wire.rs não mudou entre essas revisões. Nenhum fonte original é alterado. `assets/kyo.png` é o ícone fornecido pelo usuário. Referências: interface Ardia e funções adicionais Yab; nenhuma integração de IA.

## Estado atual

O cliente Rust inicializa o Hub oficial e recebe frames CPU por memória compartilhada. O teste real exibiu a página local com texto e campo de entrada; a captura foi inspecionada visualmente. O diagnóstico de navegação também carregou https://example.com/ e confirmou o frame recebido. O importador valida descritores, dimensões e tamanho do arquivo, e converte pixels para RGBA sem alterar a memória do compositor.

Há uma janela Iced experimental (`kyo-window`) com marca, endereço, apresentação contínua e encaminhamento inicial de mouse/teclado. Ela usa tiny-skia; no teste local o backend GPU do Iced não apresentou as imagens corretamente. A interface final Ardia, organização, persistência, favoritos, histórico e downloads ainda não estão implementados. Esta janela não é a entrega do alpha.

O gerador IPC upstream não gera todo o Hub em Rust: falha em `JsonValue`. O cliente implementa explicitamente as operações usadas e extrai IDs das definições originais, preservando os slots de respostas síncronas. A resposta de inicialização é decodificada somente até seu prefixo documentado. Não usar um Hub de outra revisão.

Motor validado: artefato oficial GitHub Actions `15135903597` (release `2026.48.0`, workflow `45853363980`), SHA-256 `2f2c155c7116e87e25cb9e530a2afd8e566ad6d46b57681898e27489d57c37ab`. Binários externos ficam apenas em `Build/`, não no Git.

## Verificação

A partir da raiz do fork:

```sh
cargo test --manifest-path Kyo/Cargo.toml --locked
cargo fmt --manifest-path Kyo/Cargo.toml --check
cargo clippy --manifest-path Kyo/Cargo.toml --locked --all-targets -- -D warnings
```

Para construir o motor, seguir `Documentation/BuildInstructionsLadybird.md`, instalar as dependências de sistema e usar `python Meta/ladybird.py build -j 2 Hub`. A compilação dos serviços precisa ser concluída antes do teste real; somente o alvo Hub não garante que todos os executáveis auxiliares estejam construídos.

Quando Hub e seus auxiliares estiverem disponíveis, usar um caminho de perfil absoluto e novo, exclusivo para diagnóstico:

```sh
cargo run --manifest-path Kyo/Cargo.toml --locked --bin kyo -- --probe-engine /caminho/Hub /tmp/kyo-perfil-diagnostico-novo
```

A janela experimental pode ser compilada com `cargo build --manifest-path Kyo/Cargo.toml --locked --features gui --bin kyo-window` e executada com os mesmos dois argumentos (Hub e perfil de teste novo).

Trocar `--probe-engine` por `--probe-navigation` testa a navegação externa para example.com. Ambos têm limite de 30 segundos para o teste.

O diagnóstico mantém a sandbox ativada, solicita pintura CPU, prepara configurações sem rede em segundo plano/relatórios/checagem de atualização e não anuncia tradutor ou assistentes. Aguarda InitializeResponse por até 30 segundos e encerra o Hub ao sair. A saída `rendered-test-page-confirmed` confirma pixels do conteúdo local de teste. Isso não equivale a compatibilidade de sites ou ao alpha completo. Não usa perfis pessoais do Ladybird.

## Próximo marco

Concluir os testes de mouse, teclado, composição IME e ciclo de vida da janela experimental. A apresentação no Wayland, o redimensionamento observado e a navegação externa pelo diagnóstico estão validados; a navegação completa pela interface ainda precisa de reteste após o ajuste do campo de endereço. Depois desenvolver a interface final Ardia e os recursos de organização e privacidade descritos em `ROADMAP.md`. X11, composição IME e funcionalidades do alpha ainda precisam de validação.
