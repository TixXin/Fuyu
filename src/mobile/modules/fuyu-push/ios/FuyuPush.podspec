Pod::Spec.new do |s|
  s.name           = 'FuyuPush'
  s.version        = '0.1.0'
  s.summary        = 'Native base of Fuyu push notifications'
  s.description    = 'Tells JavaScript which keychain access groups the app shares with its notification service extension'
  s.license        = 'MIT'
  s.author         = 'Fuyu'
  s.homepage       = 'https://github.com/TixXin/fuyu'
  s.platforms      = { :ios => '16.4' }
  s.source         = { git: 'https://github.com/TixXin/fuyu.git' }
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = "**/*.{h,m,swift}"
  s.pod_target_xcconfig = {
    'DEFINES_MODULE' => 'YES',
    'SWIFT_COMPILATION_MODE' => 'wholemodule'
  }
end
