# SPDX-License-Identifier: MIT
"""Check Lab's private v2 export against the public MVS diagnostic profile."""


def validate(export, config, suite, ids, preset):
    if (export['schema'] != 'retroflux.workload.v2' or export['project'] != config['project']['name']
            or [(r['suite'], r['id']) for r in export['cases']] != [(suite, key) for key in ids]):
        raise ValueError(f'{suite}: Lab workload does not match registered cases')
    for route in export['cases']:
        native = route['native']
        if (route['group'] != 'diagnostics' or route['mode'] != 'mvs'
                or route['candidate_options'] != config['modes']['mvs']['candidate_options']
                or native['single_pad'] is not False or native['kind'] != 'intact_zip'
                or route['zip_member'] is not None):
            raise ValueError(f'{suite}: expected an intact MVS ZIP and diagnostic settings')
        files = native['firmware']
        if (len(files) != 1 or files[0]['name'] != 'neogeo.zip'
                or files[0]['pin'] != preset['firmware']['neogeo.zip']):
            raise ValueError(f'{suite}: expected the pinned MVS firmware')
