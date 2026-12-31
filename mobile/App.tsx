import { useEffect, useReducer, useRef } from 'react'
import { Linking, ScrollView, StatusBar, StyleSheet, Text, View } from 'react-native'
import { SafeAreaProvider, SafeAreaView } from 'react-native-safe-area-context'
import { isRunningInExpoGo } from 'expo'
import Constants from 'expo-constants'
import { Check, Languages, Settings, ShieldCheck, TriangleAlert } from 'lucide-react-native'
import app from './app.json'
import { Button, colors } from './src/Controls'
import { Dialog } from './src/Feedback'
import { messages } from './src/messages'
import { destination } from './src/routes'
import { initial, starter } from './src/starter'
import { useTelemetry } from './src/useTelemetry'

export default function App() {
  const [state, dispatch] = useReducer(starter, initial)
  const qa = useTelemetry(state, dispatch)
  const t = messages[state.locale]
  const language = () => qa.onAction('language')
  const close = () => qa.onAction('back')
  const opened = useRef(false)

  useEffect(() => {
    const scheme = Constants.expoConfig?.scheme
    function open(url: string) {
      opened.current = true
      const link = destination(url, typeof scheme === 'string' ? scheme : '', isRunningInExpoGo())
      if (link) dispatch({ link })
    }

    let live = true
    const listener = Linking.addEventListener('url', ({ url }) => open(url))
    // A delayed launch URL must not override a newer link or reopen settings on Fast Refresh.
    Linking.getInitialURL().then(url => {
      if (live && url && !opened.current) open(url)
    }).catch(() => {})
    return () => { live = false; listener.remove() }
  }, [])

  return (
    <SafeAreaProvider>
      <StatusBar barStyle="dark-content" />
      <SafeAreaView style={styles.root} onLayout={qa.onLayout}>
        <ScrollView contentContainerStyle={styles.home}>
          <View style={styles.brand} accessible={false}>
            <View style={styles.mark} />
          </View>
          <Text testID="welcome" style={styles.welcome}>{t.welcome}</Text>
          <Text testID="app-name" accessibilityRole="header" style={styles.name}>{app.expo.name}</Text>
          <View style={styles.actions}>
            <Button testID="settings" icon={Settings} label={t.settings} onPress={() => qa.onAction('settings')} />
            <Button testID="language" icon={Languages} variant="link" label={t.language} onPress={language} />
          </View>
        </ScrollView>
      </SafeAreaView>
      <Dialog visible={state.screen === 'settings'} title={t.settings} onClose={close}
        action={<Button testID="settings-language" icon={Languages} variant="link" label={t.language} onPress={language} />}>
        <Text style={styles.note}>{state.locale === 'zh'
          ? '语言设置仅在本次运行中生效。'
          : 'Your language choice lasts for this session.'}</Text>
        {qa.available && (
          <>
            <Text style={styles.note}>{t.consent}</Text>
            <Button key={qa.enabled ? 'stop' : 'start'} testID="qa-consent" variant="secondary" icon={ShieldCheck}
              label={qa.enabled ? t.stopSharing : t.share} onPress={qa.enabled ? qa.stopSharing : qa.startSharing} />
            {qa.enabled && (
              <Button testID="qa-exception" variant="link" icon={TriangleAlert}
                label={qa.caught ? t.caught : t.testException} onPress={qa.testException} />
            )}
          </>
        )}
        <Button testID="done" label={t.done} icon={Check} onPress={close} />
      </Dialog>
    </SafeAreaProvider>
  )
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: colors.paper },
  home: { flexGrow: 1, justifyContent: 'center', alignItems: 'center', padding: 24 },
  brand: {
    height: 66, width: 66, borderRadius: 20, backgroundColor: colors.accent,
    alignItems: 'center', justifyContent: 'center', marginBottom: 22,
  },
  mark: { width: 28, height: 28, borderColor: 'white', borderWidth: 5, borderRadius: 8, transform: [{ rotate: '45deg' }] },
  welcome: { color: colors.muted, fontSize: 17, textAlign: 'center' },
  name: { marginTop: 6, color: colors.ink, fontSize: 34, fontWeight: '700', textAlign: 'center' },
  actions: { marginTop: 30, gap: 8, width: '100%', maxWidth: 300 },
  note: { color: colors.muted, fontSize: 16, lineHeight: 24 },
})
