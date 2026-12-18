#
# Pebble build rules. The watch app is Rust (src/watch, built by cargo into a
# static library per platform) linked with a small C shim (src/c); the phone
# side is PebbleKit JS compiled from TypeScript by scripts/build.sh.
#
import os
import os.path
import json
import re
import subprocess

from waflib.TaskGen import after_method, feature

# Rust target triple for each Pebble platform's CPU.
RUST_TARGETS = {
    'aplite': 'thumbv7m-none-eabi',
    'basalt': 'thumbv7em-none-eabi',
    'chalk': 'thumbv7em-none-eabi',
    'diorite': 'thumbv7em-none-eabi',
    'flint': 'thumbv7em-none-eabi',
    'emery': 'thumbv8m.main-none-eabi',
    'gabbro': 'thumbv8m.main-none-eabi',
}
RUST_LIB = 'infowatch'

top = '.'
out = 'build'


def options(ctx):
    ctx.load('pebble_sdk')


def configure(ctx):
    """
    This method is used to configure your build. ctx.load(`pebble_sdk`) automatically configures
    a build for each valid platform in `targetPlatforms`. Platform-specific configuration: add your
    change after calling ctx.load('pebble_sdk') and make sure to set the correct environment first.
    Universal configuration: add your change prior to calling ctx.load('pebble_sdk').
    """
    ctx.load('pebble_sdk')


def build(ctx):
    ctx.load('pebble_sdk')

    with open('package.json') as package_file:
        package = json.load(package_file)

    enable_memory_logging = os.environ.get('ENABLE_MEMORY_LOGGING', '').strip().lower() in ('1', 'true', 'yes', 'on')
    fixture_name = os.environ.get('FIXTURE', '').strip()
    fixture_now = None
    fixture_clock_24h = None
    fixture_battery = None
    if fixture_name:
        if not re.match(r'^[a-z0-9][a-z0-9-]*$', fixture_name):
            ctx.fatal('FIXTURE must be a fixture slug like "readme" or "rainy-night"')
        fixture_path = os.path.join('fixtures', '{}.json'.format(fixture_name))
        if not os.path.exists(fixture_path):
            ctx.fatal('Fixture not found: {}'.format(fixture_path))
        with open(fixture_path) as fixture_file:
            fixture = json.load(fixture_file)
        watch_fixture = fixture.get('watch', {})
        fixture_now = watch_fixture.get('now')
        if not isinstance(fixture_now, dict):
            ctx.fatal('Fixture {} must define watch.now'.format(fixture_path))
        for field in ('year', 'month', 'day', 'hour', 'minute', 'second'):
            if field not in fixture_now:
                ctx.fatal('Fixture {} must define watch.now.{}'.format(fixture_path, field))
            try:
                fixture_now[field] = int(fixture_now[field])
            except (TypeError, ValueError):
                ctx.fatal('Fixture watch.now.{} must be an integer'.format(field))
        if not (1 <= fixture_now['month'] <= 12):
            ctx.fatal('Fixture watch.now.month must be 1-12')
        if not (1 <= fixture_now['day'] <= 31):
            ctx.fatal('Fixture watch.now.day must be 1-31')
        if not (0 <= fixture_now['hour'] <= 23):
            ctx.fatal('Fixture watch.now.hour must be 0-23')
        if not (0 <= fixture_now['minute'] <= 59):
            ctx.fatal('Fixture watch.now.minute must be 0-59')
        if not (0 <= fixture_now['second'] <= 59):
            ctx.fatal('Fixture watch.now.second must be 0-59')
        watch_settings = fixture.get('watchSettings', {})
        time_format = watch_settings.get('timeFormat')
        if time_format:
            if time_format not in ('12h', '24h'):
                ctx.fatal('Fixture watchSettings.timeFormat must be "12h" or "24h"')
            fixture_clock_24h = '1' if time_format == '24h' else '0'
        battery_fixture = watch_fixture.get('battery')
        if battery_fixture is not None:
            if not isinstance(battery_fixture, dict):
                ctx.fatal('Fixture watch.battery must be an object')
            fixture_battery = {}
            if 'percent' not in battery_fixture:
                ctx.fatal('Fixture watch.battery.percent is required when watch.battery is defined')
            try:
                fixture_battery['percent'] = int(battery_fixture['percent'])
            except (TypeError, ValueError):
                ctx.fatal('Fixture watch.battery.percent must be an integer')
            if not (0 <= fixture_battery['percent'] <= 100):
                ctx.fatal('Fixture watch.battery.percent must be 0-100')
            charging = battery_fixture.get('charging', False)
            if isinstance(charging, bool):
                fixture_battery['charging'] = '1' if charging else '0'
            else:
                ctx.fatal('Fixture watch.battery.charging must be true or false')

    # Compile-time settings for the Rust app (read with option_env!).
    rust_env = {}
    if enable_memory_logging:
        rust_env['FCW2_ENABLE_MEMORY_LOGGING'] = '1'
    if fixture_now:
        for field in ('year', 'month', 'day', 'hour', 'minute', 'second'):
            rust_env['FCW2_FIXTURE_NOW_{}'.format(field.upper())] = str(fixture_now[field])
    # watchSettings.timeFormat is validated above but unused: the face always
    # shows a 24-hour clock (the C app ignored it too).
    if fixture_battery is not None:
        rust_env['FCW2_FIXTURE_BATTERY_PERCENT'] = str(fixture_battery['percent'])
        rust_env['FCW2_FIXTURE_BATTERY_CHARGING'] = fixture_battery['charging']

    # pebble-sdk's message_keys! macro reads the key numbering from here.
    write_message_keys_json(ctx)

    binaries = []
    cached_env = ctx.env
    for platform in ctx.env.TARGET_PLATFORMS:
        ctx.env = ctx.all_envs[platform]
        triple = RUST_TARGETS[platform]
        target_dir = os.path.join(ctx.path.abspath(), 'target', platform)
        build_rust(ctx, platform, triple, target_dir, rust_env)

        # Suppress SDK linker-script RWX segment noise.
        # Pebble's single APP region is expected: https://sourceware.org/binutils/docs/ld/Options.html#index-_002d_002dwarn_002drwx_002dsegments
        ctx.env.LINKFLAGS += [
            '-Wl,--no-warn-rwx-segments',
            # Rust's compiler_builtins provides these; avoid duplicates.
            '-Wl,--exclude-libs,libgcc.a',
            # No unwinding (panic = "abort"), so no exception index table.
            '-Wl,--defsym=__exidx_start=0',
            '-Wl,--defsym=__exidx_end=0',
        ]
        lib_dir = os.path.join(target_dir, triple, 'release')
        ctx.env.STLIBPATH = [lib_dir]
        ctx.env.STLIB = [RUST_LIB]

        ctx.set_group(ctx.env.PLATFORM_NAME)
        app_elf = '{}/pebble-app.elf'.format(ctx.env.BUILD_DIR)
        ctx.pbl_build(source=ctx.path.ant_glob('src/c/**/*.c'), target=app_elf, bin_type='app',
                      rust_lib=ctx.root.find_node(os.path.join(lib_dir, 'lib{}.a'.format(RUST_LIB))))
        binaries.append({'platform': platform, 'app_elf': app_elf})
    ctx.env = cached_env

    ctx.set_group('bundle')
    ctx.pbl_bundle(binaries=binaries,
                   js=ctx.path.ant_glob(['src/pkjs/**/*.js',
                                         'src/pkjs/**/*.json',
                                         'src/common/**/*.js',
                                         'package.json']),
                   js_entry_file='src/pkjs/index.js')


def write_message_keys_json(ctx):
    """Write build/js/message_keys.json ({name: number}) for message_keys!.

    The SDK also generates this file, but only in a build task that runs
    after cargo; writing it now (same content) lets cargo see the keys.
    """
    keys = dict(ctx.env.MESSAGE_KEYS)
    path = ctx.env.MESSAGE_KEYS_JSON
    if not os.path.isdir(os.path.dirname(path)):
        os.makedirs(os.path.dirname(path))
    content = json.dumps(keys, sort_keys=True, indent=2)
    if not os.path.exists(path) or open(path).read() != content:
        with open(path, 'w') as f:
            f.write(content)


def build_rust(ctx, platform, triple, target_dir, rust_env):
    """Build the Rust static library for one platform.

    cargo tracks its own dependencies, so it runs on every build (a no-op
    when nothing changed) before waf links the app.
    """
    env = dict(os.environ)
    env.update(rust_env)
    env['PEBBLE_PLATFORM'] = platform
    env['CARGO_TARGET_DIR'] = target_dir
    cmd = ['cargo', 'build', '--release', '--target', triple]
    ctx.to_log('Building Rust app for {}: {}\n'.format(platform, ' '.join(cmd)))
    if subprocess.call(cmd, cwd=ctx.path.abspath(), env=env) != 0:
        ctx.fatal('cargo build failed for {}'.format(platform))


@feature('cprogram')
@after_method('apply_link')
def link_rust_lib(self):
    """waf does not track STLIB files: make the link depend on the Rust
    library so a rebuilt library relinks the app."""
    rust_lib = getattr(self, 'rust_lib', None)
    if rust_lib is not None:
        self.link_task.dep_nodes.append(rust_lib)
